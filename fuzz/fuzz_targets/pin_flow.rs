#![no_main]

use libfuzzer_sys::fuzz_target;
use pico_ledger_core::{
    signals::{CommandQueueFull, Effects, Message, SignerMessage},
    ui::screens::pin_screen::PinScreen,
};

struct Sink;

impl Effects for Sink {
    fn send(&mut self, _: SignerMessage) -> Result<(), CommandQueueFull> {
        Ok(())
    }
}

fuzz_target!(|bytes: &[u8]| {
    let Some((&mode, events)) = bytes.split_first() else {
        return;
    };
    let creating = mode & 1 == 0;
    let mut screen = PinScreen::new();
    let mut effects = Sink;

    for event in events {
        let message = match event % 3 {
            0 => Message::Next,
            1 => Message::Back,
            _ => Message::Select,
        };
        if screen.update(message, creating, &mut effects).is_some() {
            screen = PinScreen::new();
        }
    }
});
