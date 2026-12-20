use super::layout::screen;
use crate::ui::screens::pin_screen::PinScreen;
use buoyant::view::{Text, View};
use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::pixelcolor::BinaryColor;

use crate::signals::Message;
use crate::ui::screens::home_screen::HomeScreen;
use crate::ui::screens::seed_phrase_screen::SeedPhraseScreen;
use crate::ui::state::AppModel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingReason {
    GeneratingSeedPhrase,
    CheckingPassword,
    StorageFault,
}

pub struct LoadingScreen {
    loading_reason: LoadingReason,
}

impl LoadingScreen {
    pub fn new(loading_reason: LoadingReason) -> Self {
        Self { loading_reason }
    }

    pub fn view(&self) -> impl View<BinaryColor, AppModel> {
        let (title, status) = match self.loading_reason {
            LoadingReason::GeneratingSeedPhrase => ("Please wait", "Creating wallet..."),
            LoadingReason::CheckingPassword => ("Please wait", "Checking code..."),
            LoadingReason::StorageFault => ("Wallet storage", "Storage unavailable"),
        };
        screen(title, Text::new(status, &FONT_6X10), "")
    }

    pub fn update(
        &mut self,
        message: Message,
        _effects: &mut impl crate::signals::Effects,
    ) -> Option<AppModel> {
        match message {
            Message::SeedPhraseGenerated(words) => {
                if self.loading_reason == LoadingReason::GeneratingSeedPhrase {
                    Some(AppModel::SeedPhrase(SeedPhraseScreen::new(words)))
                } else {
                    None
                }
            }
            Message::PasswordChecked(is_valid) => {
                if self.loading_reason == LoadingReason::CheckingPassword {
                    if is_valid {
                        Some(AppModel::Home(HomeScreen::new()))
                    } else {
                        Some(AppModel::Lock(PinScreen::with_error()))
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}
