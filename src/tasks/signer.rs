use crate::signals::{
    Message, SignerMessage, UsbResponse, MESSAGE_QUEUE, SIGNER_CHANNEL, USB_RESPONSE_CHANNEL,
};
use embassy_rp::peripherals::TRNG;
use embassy_rp::trng::Trng;
use pico_ledger_core::wallet::{PreparedPsbt, Wallet};
#[cfg(feature = "test-mode")]
use pico_ledger_core::wallet::{TEST_MODE_ENTROPY, TEST_MODE_PASSWORD};

enum Approval {
    Transaction(PreparedPsbt),
    Descriptor(alloc::string::String),
}

struct PendingRequest {
    id: u16,
    approval: Approval,
}

async fn respond(request_id: u16, result: Result<alloc::vec::Vec<u8>, &'static str>) {
    USB_RESPONSE_CHANNEL
        .send(UsbResponse { request_id, result })
        .await;
}

#[embassy_executor::task]
pub async fn signer_task(mut trng: Trng<'static, TRNG>) -> ! {
    #[cfg(feature = "test-mode")]
    log_warn!("UNSAFE TEST MODE: deterministic public wallet; never fund it");
    let mut wallet = Wallet::default();
    let mut pending: Option<PendingRequest> = None;
    loop {
        match SIGNER_CHANNEL.receive().await {
            SignerMessage::GenerateSeed { password } => {
                if wallet.is_initialized() {
                    continue;
                }
                let mut entropy = [0; 32];
                let mut nonce = [0; 12];
                trng.fill_bytes(&mut entropy).await;
                trng.fill_bytes(&mut nonce).await;
                #[cfg(feature = "test-mode")]
                let (mut entropy, password) = {
                    let _ = password;
                    (TEST_MODE_ENTROPY, TEST_MODE_PASSWORD)
                };
                match wallet.generate(&mut entropy, &password, nonce) {
                    Ok(words) => {
                        MESSAGE_QUEUE
                            .send(Message::SeedPhraseGenerated(words))
                            .await;
                    }
                    Err(err) => log_error!("Seed generation failed: {}", err),
                }
            }
            SignerMessage::Lock => {
                wallet.lock();
                if let Some(request) = pending.take() {
                    respond(request.id, Err("Device locked")).await;
                }
            }
            SignerMessage::CheckPassword { password } => {
                #[cfg(not(feature = "test-mode"))]
                let valid = wallet.unlock(&password).is_ok();
                #[cfg(feature = "test-mode")]
                let valid =
                    password == TEST_MODE_PASSWORD && wallet.unlock(&TEST_MODE_PASSWORD).is_ok();
                MESSAGE_QUEUE.send(Message::PasswordChecked(valid)).await;
            }
            SignerMessage::ReviewPsbt { request_id, bytes } => {
                if pending.is_some() {
                    respond(request_id, Err("Another request is pending")).await;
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
                    Err(error) => respond(request_id, Err(error)).await,
                }
            }
            SignerMessage::ExportDescriptor { request_id } => {
                if pending.is_some() {
                    respond(request_id, Err("Another request is pending")).await;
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
                    Err(error) => respond(request_id, Err(error)).await,
                }
            }
            command => {
                let Some(request) = pending.as_ref() else {
                    continue;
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
                    continue;
                }
                let Some(request) = pending.take() else {
                    continue;
                };
                let result = match (request.approval, command) {
                    (Approval::Transaction(prepared), SignerMessage::ApprovePsbt { .. }) => {
                        let mut randomness = [0; 32];
                        trng.fill_bytes(&mut randomness).await;
                        prepared.sign(&wallet, &mut randomness)
                    }
                    (Approval::Descriptor(descriptor), SignerMessage::ApproveDescriptor { .. }) => {
                        Ok(descriptor.into_bytes())
                    }
                    (Approval::Transaction(_), _) => Err("Transaction rejected on device"),
                    (Approval::Descriptor(_), _) => Err("Descriptor export rejected on device"),
                };
                respond(request_id, result).await;
            }
        }
    }
}
