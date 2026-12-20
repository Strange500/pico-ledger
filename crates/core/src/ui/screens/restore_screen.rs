use alloc::format;
use buoyant::{
    match_view,
    view::{Text, VStack, View},
};
use embedded_graphics::{
    mono_font::ascii::{FONT_10X20, FONT_6X10},
    pixelcolor::BinaryColor,
};
use zeroize::Zeroize;

use super::{
    init_screen::InitScreen,
    layout::screen,
    pin_screen::PinScreen,
    word_picker::{english_word, WordInput, WordPicker},
};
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
    pub fn view(&self) -> impl View<BinaryColor, AppModel> + use<> {
        match_view!(self.confirmed.is_some(), {
            true => screen(
                "Restore code",
                VStack::new((
                    Text::new("Use original code", &FONT_6X10),
                    Text::new("A different code", &FONT_6X10),
                    Text::new("opens another wallet", &FONT_6X10),
                )),
                "L: Cancel  R: Next",
            ),
            false => {
                let (choice, hint) = self.picker.selection(self.entered != 0);
                screen(
                    format!("Restore {:02}/24", self.entered + 1),
                    VStack::new((
                        Text::new(if self.invalid { "Check words/order" } else { hint }, &FONT_6X10),
                        Text::new(choice, &FONT_10X20),
                    )),
                    "L/R: Pick  Both: OK",
                )
            }
        }
        )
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
