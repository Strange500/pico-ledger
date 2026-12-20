use super::layout::screen;
use alloc::format;
use buoyant::view::{Text, VStack, View};
use embedded_graphics::mono_font::ascii::{FONT_10X20, FONT_6X10};
use embedded_graphics::pixelcolor::BinaryColor;

use crate::signals::{Effects, Message, SignerMessage};
use crate::ui::screens::init_screen::InitScreen;
use crate::ui::screens::loading_screen::{LoadingReason, LoadingScreen};
use crate::ui::state::AppModel;
use crate::wallet::{RecoveryPhrase, TEST_MODE_PASSWORD};

const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const ERASE: usize = DIGITS.len();

pub struct PinScreen {
    digits: [&'static str; 8],
    entered: usize,
    choice: usize,
    error: bool,
    first_entry: Option<[&'static str; 8]>,
    restoring: Option<RecoveryPhrase>,
}

impl PinScreen {
    pub fn new() -> Self {
        Self {
            digits: [""; 8],
            entered: 0,
            choice: 0,
            error: false,
            first_entry: None,
            restoring: None,
        }
    }

    pub fn with_error() -> Self {
        Self {
            error: true,
            ..Self::new()
        }
    }

    pub(super) fn for_restore(phrase: RecoveryPhrase) -> Self {
        Self {
            restoring: Some(phrase),
            ..Self::new()
        }
    }

    fn cancel_choice(&self) -> usize {
        ERASE + usize::from(self.entered != 0)
    }

    pub fn view(&self, creating: bool) -> impl View<BinaryColor, AppModel> + use<> {
        let (mut title, mut hint) = match (creating, self.first_entry.is_some(), self.error) {
            (true, true, _) => ("Confirm code", "Enter the same code"),
            (true, false, true) => ("Set code", "Codes did not match"),
            (true, false, false) => ("Set code", "Needed for recovery"),
            (false, _, true) => ("Unlock", "Wrong code. Retry."),
            (false, _, false) => ("Unlock", "Enter 8-digit code"),
        };
        if self.restoring.is_some() {
            title = if self.first_entry.is_some() {
                "Confirm code"
            } else {
                "Restore code"
            };
            if self.first_entry.is_none() && !self.error {
                hint = "Use original code";
            }
        }
        if cfg!(feature = "test-mode") {
            hint = if self.error {
                "Retry with 00000000"
            } else {
                "Use 00000000"
            };
        }
        let selection = if self.entered == self.digits.len() {
            "Retry"
        } else if self.restoring.is_some() && self.choice == self.cancel_choice() {
            "Cancel"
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
            if self.restoring.is_some() && self.entered == self.digits.len() {
                "L: Cancel Both: OK"
            } else {
                "L/R: Pick  Both: OK"
            },
        )
    }

    pub fn update(
        &mut self,
        message: Message,
        creating: bool,
        effects: &mut impl Effects,
    ) -> Option<AppModel> {
        let choices = self.cancel_choice() + usize::from(self.restoring.is_some());
        match message {
            Message::Next if self.entered < self.digits.len() => {
                self.choice = (self.choice + 1) % choices
            }
            Message::Back if self.entered < self.digits.len() => {
                self.choice = (self.choice + choices - 1) % choices
            }
            Message::Back if self.restoring.is_some() => {
                return Some(AppModel::Init(InitScreen::new()));
            }
            Message::Select if self.restoring.is_some() && self.choice == self.cancel_choice() => {
                return Some(AppModel::Init(InitScreen::new()));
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
                                    restoring: self.restoring.take(),
                                    ..Self::new()
                                };
                                return None;
                            }
                            Some(first) if first != password => {
                                *self = Self {
                                    restoring: self.restoring.take(),
                                    ..Self::with_error()
                                };
                                return None;
                            }
                            Some(_) => {}
                        }
                        if let Some(phrase) = &self.restoring {
                            (
                                SignerMessage::RestoreWallet {
                                    phrase: phrase.clone(),
                                    password,
                                },
                                LoadingReason::RestoringWallet,
                            )
                        } else {
                            (
                                SignerMessage::GenerateSeed { password },
                                LoadingReason::GeneratingSeedPhrase,
                            )
                        }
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
