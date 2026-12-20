use super::layout::screen;
use alloc::format;
use buoyant::{
    layout::HorizontalAlignment,
    view::{Text, VStack, View},
};
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::pixelcolor::BinaryColor;

use crate::signals::{Message, SignerMessage};
use crate::ui::screens::home_screen::HomeScreen;
use crate::ui::state::AppModel;

#[derive(PartialEq, Eq)]
enum SaveState {
    Reviewing,
    Saving,
    Failed,
}

pub struct SeedPhraseScreen {
    pub words: [&'static str; 24],
    pub step: usize,
    save: SaveState,
}

impl SeedPhraseScreen {
    pub fn new(words: [&'static str; 24]) -> Self {
        Self {
            words,
            step: 0,
            save: SaveState::Reviewing,
        }
    }

    pub fn view(&self) -> impl View<BinaryColor, AppModel> + use<> {
        let start = self.step * 3;

        let [w1, w2, w3] = match self.words.get(start..start + 3) {
            Some(&[a, b, c]) => [a, b, c],
            _ => ["", "", ""],
        };

        let controls = match (&self.save, self.step) {
            (SaveState::Saving, _) => "Saving wallet...",
            (SaveState::Failed, 7) => "Save failed. R:Retry",
            (_, 0) => "R: Next",
            (_, 7) => "L: Back  R: Finish",
            _ => "L: Back  R: Next",
        };
        screen(
            format!("Backup {}/8", self.step + 1),
            VStack::new((
                Text::new(format!("{:02}  {w1}", start + 1), &FONT_6X10),
                Text::new(format!("{:02}  {w2}", start + 2), &FONT_6X10),
                Text::new(format!("{:02}  {w3}", start + 3), &FONT_6X10),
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
        match message {
            Message::WalletSaved(true) if self.save == SaveState::Saving => {
                return Some(AppModel::Home(HomeScreen::new()));
            }
            Message::WalletSaved(false) if self.save == SaveState::Saving => {
                self.save = SaveState::Failed;
            }
            Message::Next if self.save != SaveState::Saving => {
                if self.step < 7 {
                    self.step += 1;
                } else {
                    self.save = if effects.send(SignerMessage::SaveWallet).is_ok() {
                        SaveState::Saving
                    } else {
                        SaveState::Failed
                    };
                }
            }
            Message::Back if self.save != SaveState::Saving => {
                self.step = self.step.saturating_sub(1);
            }
            _ => {}
        }
        None
    }
}
