//! The shared display task talks only to these local harness channels.

use core::sync::atomic::{AtomicBool, AtomicU32};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};

use pico_ledger_core::signals::Message;
pub(crate) use pico_ledger_core::signals::SignerMessage;

pub(crate) static MESSAGE_QUEUE: Channel<CriticalSectionRawMutex, Message, 4> = Channel::new();
pub(crate) static SIGNER_CHANNEL: Channel<CriticalSectionRawMutex, SignerMessage, 4> =
    Channel::new();
pub(crate) static DISPLAY_READY: AtomicBool = AtomicBool::new(false);
pub(crate) static DISPLAY_FRAME: AtomicU32 = AtomicU32::new(0);
pub(crate) static SIGN_HOLD_FRAME: AtomicU32 = AtomicU32::new(0);
