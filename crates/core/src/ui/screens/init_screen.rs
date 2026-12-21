use crate::ui::screens::pin_screen::PinScreen;
use crate::ui::screens::restore_screen::RestoreScreen;

use crate::signals::Message;
use crate::ui::screen::{Line, Screen};
use crate::ui::state::AppModel;

pub struct InitScreen;

impl InitScreen {
    pub fn new() -> Self {
        Self
    }

    pub fn screen(&self) -> Screen {
        Screen::new(
            if cfg!(feature = "test-mode") {
                "Public keys"
            } else {
                "Welcome"
            },
            [
                Line::prominent("Pico Ledger"),
                Line::text(if cfg!(feature = "test-mode") {
                    "Never fund this build"
                } else {
                    "Testnet only"
                }),
                Line::text("Saved after backup"),
            ],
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
