use alloc::format;
use buoyant::view::{padding::Edges, prelude::*, Spacer, Text, VStack, View};
use embedded_graphics::mono_font::ascii::{FONT_10X20, FONT_6X10};
use embedded_graphics::pixelcolor::BinaryColor;

use crate::signals::{Effects, Message, SignerMessage};
use crate::ui::screens::loading_screen::{LoadingReason, LoadingScreen};
use crate::ui::state::AppModel;

const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const ERASE: usize = DIGITS.len();

pub struct PinScreen {
    digits: [&'static str; 8],
    entered: usize,
    choice: usize,
    error: bool,
}

impl PinScreen {
    pub fn new() -> Self {
        Self {
            digits: [""; 8],
            entered: 0,
            choice: 0,
            error: false,
        }
    }

    pub fn with_error() -> Self {
        Self {
            error: true,
            ..Self::new()
        }
    }

    pub fn view(&self, creating: bool) -> impl View<BinaryColor, AppModel> + use<> {
        let title = match (creating, self.error) {
            (true, _) => "Set 8-digit code",
            (false, true) => "Wrong code. Retry.",
            (false, false) => "Enter 8-digit code",
        };
        let hint = if creating { "Needed for recovery" } else { "" };
        let selection = if self.entered == self.digits.len() {
            "Retry"
        } else {
            DIGITS.get(self.choice).copied().unwrap_or("Erase")
        };
        let progress = format!("{}  {}/8", &"********"[..self.entered], self.entered);
        VStack::new((
            Text::new(title, &FONT_6X10),
            Text::new(hint, &FONT_6X10),
            Text::new(progress, &FONT_6X10),
            Text::new(selection, &FONT_10X20),
            Spacer::default(),
            Text::new("L/R: Pick  Both: OK", &FONT_6X10),
        ))
        .padding(Edges::Horizontal, 4)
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
