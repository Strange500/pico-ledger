use super::layout::screen;
use crate::ui::screens::pin_screen::PinScreen;
use crate::ui::screens::restore_screen::RestoreScreen;
use buoyant::view::{Text, VStack, View};
use embedded_graphics::mono_font::ascii::{FONT_10X20, FONT_6X10};
use embedded_graphics::pixelcolor::BinaryColor;

use crate::signals::Message;
use crate::ui::state::AppModel;

pub struct InitScreen;

impl InitScreen {
    pub fn new() -> Self {
        Self
    }

    pub fn view(&self) -> impl View<BinaryColor, AppModel> {
        screen(
            if cfg!(feature = "test-mode") {
                "Public keys"
            } else {
                "Welcome"
            },
            VStack::new((
                Text::new("Pico Ledger", &FONT_10X20),
                Text::new(
                    if cfg!(feature = "test-mode") {
                        "Never fund this build"
                    } else {
                        "Testnet only"
                    },
                    &FONT_6X10,
                ),
                Text::new("Saved after backup", &FONT_6X10),
            )),
            if cfg!(feature = "test-mode") {
                "R: Start setup"
            } else {
                "L: Restore  R: New"
            },
        )
    }

    pub fn update(
        &mut self,
        message: Message,
        _effects: &mut impl crate::signals::Effects,
    ) -> Option<AppModel> {
        match message {
            Message::Next => Some(AppModel::PasswordCreation(PinScreen::new())),
            Message::Back if !cfg!(feature = "test-mode") => {
                Some(AppModel::Restore(RestoreScreen::default()))
            }
            _ => None,
        }
    }
}

impl Default for InitScreen {
    fn default() -> Self {
        Self::new()
    }
}
