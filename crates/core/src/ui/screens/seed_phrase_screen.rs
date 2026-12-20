use super::layout::screen;
use alloc::{format, string::String};
use buoyant::{
    layout::HorizontalAlignment,
    view::{Text, VStack, View},
};
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::pixelcolor::BinaryColor;

use super::word_picker::{english_word, WordInput, WordPicker};
use crate::signals::{Message, SignerMessage};
use crate::ui::screens::home_screen::HomeScreen;
use crate::ui::state::AppModel;

const BACKUP_CHECK_WORDS: [usize; 3] = [3, 11, 23];

enum BackupState {
    Reviewing,
    Checking { position: usize, picker: WordPicker },
    Mismatch,
    Verified,
    Saving,
    Failed,
}

pub struct SeedPhraseScreen {
    pub words: [&'static str; 24],
    pub step: usize,
    state: BackupState,
}

impl SeedPhraseScreen {
    pub fn new(words: [&'static str; 24]) -> Self {
        Self {
            words,
            step: 0,
            state: BackupState::Reviewing,
        }
    }

    pub fn view(&self) -> impl View<BinaryColor, AppModel> + use<> {
        let start = self.step * 3;

        let [w1, w2, w3] = match self.words.get(start..start + 3) {
            Some(&[a, b, c]) => [a, b, c],
            _ => ["", "", ""],
        };

        let (title, [a, b, c], controls) = match &self.state {
            BackupState::Reviewing => (
                format!("Backup {}/8", self.step + 1),
                [
                    format!("{:02}  {w1}", start + 1),
                    format!("{:02}  {w2}", start + 2),
                    format!("{:02}  {w3}", start + 3),
                ],
                match self.step {
                    0 => "R: Next",
                    7 => "L: Back  R: Check",
                    _ => "L: Back  R: Next",
                },
            ),
            BackupState::Checking { position, picker } => {
                let (choice, hint) = picker.selection(false);
                (
                    format!("Check word {:02}", BACKUP_CHECK_WORDS[*position] + 1),
                    [String::from("Use your backup"), choice, String::from(hint)],
                    "L/R: Pick  Both: OK",
                )
            }
            BackupState::Mismatch => (
                String::from("Check backup"),
                [
                    String::from("Word did not match"),
                    String::from("Review your backup"),
                    String::new(),
                ],
                "L: Review  R: Retry",
            ),
            BackupState::Verified => (
                String::from("Backup checked"),
                [
                    String::from("Keep words and code"),
                    String::from("in a safe place"),
                    String::new(),
                ],
                "R: Save wallet",
            ),
            BackupState::Saving => (
                String::from("Please wait"),
                [
                    String::from("Saving wallet..."),
                    String::new(),
                    String::new(),
                ],
                "",
            ),
            BackupState::Failed => (
                String::from("Wallet storage"),
                [String::from("Save failed"), String::new(), String::new()],
                "R: Retry save",
            ),
        };
        screen(
            title,
            VStack::new((
                Text::new(a, &FONT_6X10),
                Text::new(b, &FONT_6X10),
                Text::new(c, &FONT_6X10),
            ))
            .with_alignment(HorizontalAlignment::Leading),
            controls,
        )
    }

    pub fn update(
        &mut self,
        message: Message,
        effects: &mut impl crate::signals::Effects,
    ) -> Option<AppModel> {
        match (&mut self.state, message) {
            (BackupState::Saving, Message::WalletSaved(true)) => {
                return Some(AppModel::Home(HomeScreen::new()));
            }
            (BackupState::Saving, Message::WalletSaved(false)) => {
                self.state = BackupState::Failed;
            }
            (BackupState::Reviewing, Message::Next) if self.step < 7 => self.step += 1,
            (BackupState::Reviewing | BackupState::Mismatch, Message::Next) => {
                self.state = BackupState::Checking {
                    position: 0,
                    picker: WordPicker::default(),
                };
            }
            (BackupState::Reviewing, Message::Back) => {
                self.step = self.step.saturating_sub(1);
            }
            (BackupState::Mismatch, Message::Back) => {
                self.step = 0;
                self.state = BackupState::Reviewing;
            }
            (BackupState::Checking { position, picker }, message) => {
                match picker.update(message, false) {
                    Some(WordInput::Picked(word))
                        if english_word(word) == self.words[BACKUP_CHECK_WORDS[*position]] =>
                    {
                        *position += 1;
                        if *position == BACKUP_CHECK_WORDS.len() {
                            self.state = BackupState::Verified;
                        } else {
                            *picker = WordPicker::default();
                        }
                    }
                    Some(WordInput::Picked(_)) => self.state = BackupState::Mismatch,
                    Some(WordInput::Cancel) => {
                        self.step = 0;
                        self.state = BackupState::Reviewing;
                    }
                    _ => {}
                }
            }
            (BackupState::Verified | BackupState::Failed, Message::Next) => {
                self.state = if effects.send(SignerMessage::SaveWallet).is_ok() {
                    BackupState::Saving
                } else {
                    BackupState::Failed
                };
            }
            _ => {}
        }
        None
    }
}
