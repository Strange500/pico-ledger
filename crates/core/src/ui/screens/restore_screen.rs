use alloc::format;
use zeroize::Zeroize;

use super::{
    init_screen::InitScreen,
    pin_screen::PinScreen,
    word_picker::{english_word, WordInput, WordPicker},
};
use crate::ui::screen::{Line, Screen};
use crate::{signals::Message, ui::state::AppModel, wallet::RecoveryPhrase};

#[derive(Default)]
pub struct RestoreScreen {
    picker: WordPicker,
    words: [u16; 24],
    entered: usize,
    invalid: bool,
    confirmed: Option<RecoveryPhrase>,
}

impl Drop for RestoreScreen {
    fn drop(&mut self) {
        self.words.zeroize();
    }
}

impl RestoreScreen {
    pub fn screen(&self) -> Screen {
        if self.confirmed.is_some() {
            Screen::new(
                "Restore code",
                [
                    Line::text("Use original code"),
                    Line::text("A different code"),
                    Line::text("opens another wallet"),
                ],
                "L: Cancel  R: Next",
            )
        } else {
            let (choice, hint) = self.picker.selection(self.entered != 0);
            Screen::new(
                format!("Restore {:02}/24", self.entered + 1),
                [
                    Line::text(if self.invalid {
                        "Check words/order"
                    } else {
                        hint
                    }),
                    Line::prominent(choice),
                ],
                "L/R: Pick  Both: OK",
            )
        }
    }

    pub fn update(&mut self, message: Message) -> Option<AppModel> {
        if self.confirmed.is_some() {
            return match message {
                Message::Next => self
                    .confirmed
                    .take()
                    .map(PinScreen::for_restore)
                    .map(AppModel::PasswordCreation),
                Message::Back => Some(AppModel::Init(InitScreen::new())),
                _ => None,
            };
        }
        match self.picker.update(message, self.entered != 0)? {
            WordInput::Picked(word) => {
                self.words[self.entered] = word;
                self.entered += 1;
                self.picker = WordPicker::default();
                self.invalid = false;
                if self.entered == self.words.len() {
                    let words = self.words.map(english_word);
                    if let Ok(phrase) = RecoveryPhrase::from_words(&words) {
                        self.words.zeroize();
                        self.confirmed = Some(phrase);
                        return None;
                    }
                    self.entered -= 1;
                    self.words[self.entered] = 0;
                    self.invalid = true;
                }
            }
            WordInput::Previous => {
                self.entered -= 1;
                self.words[self.entered] = 0;
                self.picker = WordPicker::default();
                self.invalid = false;
            }
            WordInput::Cancel => return Some(AppModel::Init(InitScreen::new())),
        }
        None
    }
}
