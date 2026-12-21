use alloc::{string::String, vec::Vec};

use crate::psbt::TransactionReview;
use crate::wallet::RecoveryPhrase;

#[derive(Debug, Clone, PartialEq, Eq)]
// Keep fixed-size state inline to avoid allocation in firmware message handling.
#[allow(clippy::large_enum_variant)]
pub enum Message {
    Next,
    SeedPhraseGenerated([&'static str; 24]),
    SeedPhraseFailed,
    WalletSaved(bool),
    RestoreRejected,
    Back,
    Select,
    ConfirmSignHold,
    PasswordChecked(bool),
    Lock,
    PsbtReview {
        request_id: u32,
        review: TransactionReview,
    },
    PsbtFailed {
        request_id: u32,
        error: &'static str,
    },
    PsbtSigned {
        request_id: u32,
    },
    UsbCancelled {
        request_id: u32,
    },
    PhysicalButton {
        button: PhysicalButton,
        frame: u32,
    },
    PhysicalHoldStarted {
        frame: u32,
        started_ms: u64,
    },
    PhysicalHoldEnded {
        frame: u32,
        completed: bool,
    },
    DescriptorReview {
        request_id: u32,
    },
    DescriptorFinished {
        request_id: u32,
        status: &'static str,
    },
    ReceiveAddress {
        index: u32,
        result: Result<String, &'static str>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalButton {
    Left,
    Right,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignerMessage {
    GenerateSeed {
        password: [&'static str; 8],
    },
    RestoreWallet {
        phrase: RecoveryPhrase,
        password: [&'static str; 8],
    },
    SaveWallet,
    CheckPassword {
        password: [&'static str; 8],
    },
    Lock,
    CancelUsb {
        request_id: u32,
    },
    ReviewPsbt {
        request_id: u32,
        bytes: Vec<u8>,
    },
    ApprovePsbt {
        request_id: u32,
    },
    RejectPsbt {
        request_id: u32,
    },
    ExportDescriptor {
        request_id: u32,
    },
    ApproveDescriptor {
        request_id: u32,
    },
    RejectDescriptor {
        request_id: u32,
    },
    DeriveReceiveAddress {
        index: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandQueueFull;

/// Effects implemented by the firmware channel adapter or a host test double.
pub trait Effects {
    fn send(&mut self, command: SignerMessage) -> Result<(), CommandQueueFull>;
}
