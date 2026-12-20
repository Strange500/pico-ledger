use crate::signals::{
    Message, SignerMessage, UsbResponse, MESSAGE_QUEUE, SIGNER_CHANNEL, USB_RESPONSE,
};
use crate::wallet_storage::WalletStorage;
use embassy_rp::peripherals::TRNG;
use embassy_rp::trng::Trng;
use pico_ledger_core::wallet::{PreparedPsbt, RecoveryPhrase, Wallet};
#[cfg(feature = "test-mode")]
use pico_ledger_core::wallet::{TEST_MODE_ENTROPY, TEST_MODE_PASSWORD};

enum Approval {
    Transaction(PreparedPsbt),
    Descriptor(alloc::string::String),
}

struct PendingRequest {
    id: u32,
    approval: Approval,
}

fn respond(request_id: u32, result: Result<alloc::vec::Vec<u8>, &'static str>) {
    USB_RESPONSE.signal(UsbResponse::Completed { request_id, result });
}

async fn complete_request(
    pending: &mut Option<PendingRequest>,
    command: SignerMessage,
    wallet: &Wallet,
    trng: &mut Trng<'static, TRNG>,
) {
    let Some(request) = pending.as_ref() else {
        return;
    };
    let request_id = request.id;
    let matches_request = match (&request.approval, &command) {
        (
            Approval::Transaction(_),
            SignerMessage::ApprovePsbt { request_id: id }
            | SignerMessage::RejectPsbt { request_id: id },
        )
        | (
            Approval::Descriptor(_),
            SignerMessage::ApproveDescriptor { request_id: id }
            | SignerMessage::RejectDescriptor { request_id: id },
        ) => *id == request_id,
        _ => false,
    };
    if !matches_request {
        return;
    }
    let Some(request) = pending.take() else {
        return;
    };
    let result = match (request.approval, command) {
        (Approval::Transaction(prepared), SignerMessage::ApprovePsbt { .. }) => {
            let mut randomness = [0; 32];
            trng.fill_bytes(&mut randomness).await;
            prepared.sign(wallet, &mut randomness)
        }
        (Approval::Descriptor(descriptor), SignerMessage::ApproveDescriptor { .. }) => {
            Ok(descriptor.into_bytes())
        }
        (Approval::Transaction(_), _) => Err("Transaction rejected on device"),
        (Approval::Descriptor(_), _) => Err("Descriptor export rejected on device"),
    };
    respond(request_id, result);
}

async fn generate_wallet(
    wallet: &mut Wallet,
    password: [&'static str; 8],
    trng: &mut Trng<'static, TRNG>,
) {
    #[cfg(not(feature = "test-mode"))]
    let mut entropy = {
        let mut entropy = [0; 32];
        trng.fill_bytes(&mut entropy).await;
        entropy
    };
    #[cfg(feature = "test-mode")]
    let (mut entropy, password) = {
        let _ = password;
        (TEST_MODE_ENTROPY, TEST_MODE_PASSWORD)
    };
    let mut nonce = [0; 12];
    trng.fill_bytes(&mut nonce).await;
    match wallet.generate(&mut entropy, &password, nonce) {
        Ok(words) => {
            MESSAGE_QUEUE
                .send(Message::SeedPhraseGenerated(words))
                .await;
        }
        Err(error) => log_error!("Seed generation failed: {}", error),
    }
}

async fn save_wallet(wallet: &Wallet, storage: &mut WalletStorage) -> bool {
    let result = wallet
        .encrypted_record()
        .ok_or("Wallet not initialized")
        .and_then(|record| storage.save(&record));
    if let Err(error) = &result {
        log_error!("Cannot save wallet: {}", error);
    }
    let success = result.is_ok();
    MESSAGE_QUEUE.send(Message::WalletSaved(success)).await;
    success
}

async fn restore_wallet(
    wallet: &mut Wallet,
    storage: &mut WalletStorage,
    trng: &mut Trng<'static, TRNG>,
    phrase: RecoveryPhrase,
    password: [&'static str; 8],
) -> bool {
    if cfg!(feature = "test-mode") || wallet.is_initialized() {
        drop(phrase);
        MESSAGE_QUEUE.send(Message::RestoreRejected).await;
        return false;
    }

    let mut nonce = [0; 12];
    trng.fill_bytes(&mut nonce).await;
    let result = wallet.restore(&phrase, &password, nonce);
    drop(phrase);
    if let Err(error) = result {
        log_error!("Cannot restore wallet: {}", error);
        MESSAGE_QUEUE.send(Message::RestoreRejected).await;
        return false;
    }

    save_wallet(wallet, storage).await
}

async fn show_receive_address(
    wallet: &Wallet,
    trng: &mut Trng<'static, TRNG>,
    saved: bool,
    index: u32,
) {
    let result = if saved {
        let mut randomness = [0; 32];
        trng.fill_bytes(&mut randomness).await;
        wallet.receive_address(&mut randomness, index)
    } else {
        Err("Save wallet first")
    };
    MESSAGE_QUEUE
        .send(Message::ReceiveAddress { index, result })
        .await;
}

#[embassy_executor::task]
pub async fn signer_task(
    mut trng: Trng<'static, TRNG>,
    mut wallet: Wallet,
    mut storage: WalletStorage,
) -> ! {
    #[cfg(feature = "test-mode")]
    log_warn!("UNSAFE TEST MODE: deterministic public wallet; never fund it");
    let mut saved = wallet.is_initialized();
    let mut pending: Option<PendingRequest> = None;
    loop {
        match SIGNER_CHANNEL.receive().await {
            SignerMessage::GenerateSeed { password } => {
                if !wallet.is_initialized() {
                    generate_wallet(&mut wallet, password, &mut trng).await;
                }
            }
            SignerMessage::RestoreWallet { phrase, password } => {
                saved |=
                    restore_wallet(&mut wallet, &mut storage, &mut trng, phrase, password).await;
            }
            SignerMessage::SaveWallet => {
                saved |= save_wallet(&wallet, &mut storage).await;
            }
            SignerMessage::Lock => {
                wallet.lock();
                if let Some(request) = pending.take() {
                    respond(request.id, Err("Device locked"));
                }
            }
            SignerMessage::CancelUsb { request_id } => {
                if pending
                    .as_ref()
                    .is_some_and(|request| request.id == request_id)
                {
                    pending = None;
                }
                MESSAGE_QUEUE
                    .send(Message::UsbCancelled { request_id })
                    .await;
                USB_RESPONSE.signal(UsbResponse::Cancelled);
            }
            SignerMessage::CheckPassword { password } => {
                #[cfg(not(feature = "test-mode"))]
                let valid = wallet.unlock(&password).is_ok();
                #[cfg(feature = "test-mode")]
                let valid =
                    password == TEST_MODE_PASSWORD && wallet.unlock(&TEST_MODE_PASSWORD).is_ok();
                MESSAGE_QUEUE.send(Message::PasswordChecked(valid)).await;
            }
            SignerMessage::DeriveReceiveAddress { index } => {
                show_receive_address(&wallet, &mut trng, saved, index).await;
            }
            SignerMessage::ReviewPsbt { request_id, bytes } => {
                if !saved {
                    respond(request_id, Err("Finish wallet backup first"));
                    continue;
                }
                if pending.is_some() {
                    respond(request_id, Err("Another request is pending"));
                    continue;
                }
                let mut randomness = [0; 32];
                trng.fill_bytes(&mut randomness).await;
                match wallet.prepare_psbt(&mut randomness, &bytes) {
                    Ok(prepared) => {
                        let review = prepared.review().clone();
                        pending = Some(PendingRequest {
                            id: request_id,
                            approval: Approval::Transaction(prepared),
                        });
                        MESSAGE_QUEUE
                            .send(Message::PsbtReview { request_id, review })
                            .await;
                    }
                    Err(error) => respond(request_id, Err(error)),
                }
            }
            SignerMessage::ExportDescriptor { request_id } => {
                if !saved {
                    respond(request_id, Err("Finish wallet backup first"));
                    continue;
                }
                if pending.is_some() {
                    respond(request_id, Err("Another request is pending"));
                    continue;
                }
                let mut randomness = [0; 32];
                trng.fill_bytes(&mut randomness).await;
                match wallet.account_descriptor(&mut randomness) {
                    Ok(descriptor) => {
                        pending = Some(PendingRequest {
                            id: request_id,
                            approval: Approval::Descriptor(descriptor),
                        });
                        MESSAGE_QUEUE
                            .send(Message::DescriptorReview { request_id })
                            .await;
                    }
                    Err(error) => respond(request_id, Err(error)),
                }
            }
            command => complete_request(&mut pending, command, &wallet, &mut trng).await,
        }
    }
}
