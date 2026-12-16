use super::layout::screen;
use alloc::format;
use buoyant::view::{Text, VStack, View};
use embedded_graphics::mono_font::ascii::{FONT_10X20, FONT_6X10};
use embedded_graphics::pixelcolor::BinaryColor;

use crate::signals::{Effects, Message, SignerMessage};
use crate::ui::screens::loading_screen::{LoadingReason, LoadingScreen};
use crate::ui::state::AppModel;
use crate::wallet::TEST_MODE_PASSWORD;

const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const ERASE: usize = DIGITS.len();

pub struct PinScreen {
    digits: [&'static str; 8],
    entered: usize,
    choice: usize,
    error: bool,
    first_entry: Option<[&'static str; 8]>,
}

impl PinScreen {
    pub fn new() -> Self {
        Self {
            digits: [""; 8],
            entered: 0,
            choice: 0,
            error: false,
            first_entry: None,
        }
    }

    pub fn with_error() -> Self {
        Self {
            error: true,
            ..Self::new()
        }
    }

    pub fn view(&self, creating: bool) -> impl View<BinaryColor, AppModel> + use<> {
        let (title, mut hint) = match (creating, self.first_entry.is_some(), self.error) {
            (true, true, _) => ("Confirm code", "Enter the same code"),
            (true, false, true) => ("Set code", "Codes did not match"),
            (true, false, false) => ("Set code", "Needed for recovery"),
            (false, _, true) => ("Unlock", "Wrong code. Retry."),
            (false, _, false) => ("Unlock", "Enter 8-digit code"),
        };
        if cfg!(feature = "test-mode") {
            hint = if self.error {
                "Retry with 00000000"
            } else {
                "Use 00000000"
            };
        }
        let selection = if self.entered == self.digits.len() {
            "Retry"
        } else {
            DIGITS.get(self.choice).copied().unwrap_or("Erase")
        };
        let progress = format!("{}  {}/8", &"********"[..self.entered], self.entered);
        screen(
            title,
            VStack::new((
                Text::new(hint, &FONT_6X10),
                Text::new(selection, &FONT_10X20),
                Text::new(progress, &FONT_6X10),
            )),
            "L/R: Pick  Both: OK",
        )
    }

    pub fn update(
        &mut self,
        message: Message,
        creating: bool,
        effects: &mut impl Effects,
    ) -> Option<AppModel> {
        let choices = DIGITS.len() + usize::from(self.entered != 0);
        match message {
            Message::Next if self.entered < self.digits.len() => {
                self.choice = (self.choice + 1) % choices
            }
            Message::Back if self.entered < self.digits.len() => {
                self.choice = (self.choice + choices - 1) % choices
            }
            Message::Select if self.choice == ERASE => {
                self.entered -= 1;
                self.digits[self.entered] = "";
                self.choice = 0;
            }
            Message::Select => {
                if self.entered < self.digits.len() {
                    self.digits[self.entered] = DIGITS[self.choice];
                    self.entered += 1;
                }
                if self.entered == self.digits.len() {
                    let password = self.digits;
                    let (command, reason) = if creating {
                        if cfg!(feature = "test-mode") && password != TEST_MODE_PASSWORD {
                            *self = Self::with_error();
                            return None;
                        }
                        match self.first_entry {
                            None => {
                                *self = Self {
                                    first_entry: Some(password),
                                    ..Self::new()
                                };
                                return None;
                            }
                            Some(first) if first != password => {
                                *self = Self::with_error();
                                return None;
                            }
                            Some(_) => {}
                        }
                        (
                            SignerMessage::GenerateSeed { password },
                            LoadingReason::GeneratingSeedPhrase,
                        )
                    } else {
                        (
                            SignerMessage::CheckPassword { password },
                            LoadingReason::CheckingPassword,
                        )
                    };
                    if effects.send(command).is_ok() {
                        return Some(AppModel::Loading(LoadingScreen::new(reason)));
                    }
                }
            }
            _ => {}
        }
        None
    }
}

impl Default for PinScreen {
    fn default() -> Self {
        Self::new()
    }
}
