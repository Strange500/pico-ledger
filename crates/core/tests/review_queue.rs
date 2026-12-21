//! Temporary diagnostic for a forced full signer queue, not a retry regression test.
//! Run with `cargo test -p pico-ledger-core --target x86_64-unknown-linux-gnu
//! --test review_queue -- --nocapture`. Replace it with a delivery contract test
//! when a retry mechanism is designed. It does not exercise USB or the executor.

use std::collections::VecDeque;

use bitcoin::hashes::Hash;
use pico_ledger_core::{
    psbt::TransactionReview,
    signals::{CommandQueueFull, Effects, Message, SignerMessage},
    ui::{
        screens::{home_screen::HomeScreen, pin_screen::PinScreen},
        state::AppModel,
    },
};

// Model the firmware's four-slot signer queue and retain failed sends for inspection.
#[derive(Default)]
struct BoundedEffects {
    queue: VecDeque<SignerMessage>,
    refused: Vec<SignerMessage>,
}

impl Effects for BoundedEffects {
    fn send(&mut self, message: SignerMessage) -> Result<(), CommandQueueFull> {
        if self.queue.len() == 4 {
            self.refused.push(message);
            return Err(CommandQueueFull);
        }
        self.queue.push_back(message);
        Ok(())
    }
}

fn psbt_review(request_id: u32) -> Message {
    Message::PsbtReview {
        request_id,
        review: TransactionReview {
            txid: bitcoin::Txid::all_zeros(),
            version: 2,
            lock_time: 0,
            input_count: 1,
            sequences: vec![u32::MAX],
            total_input_sat: 100_000,
            total_output_sat: 99_000,
            fee_sat: 1_000,
            outputs: vec![],
        },
    }
}

#[test]
fn inspect_automatic_rejection_when_signer_queue_is_full() {
    for receive in [false, true] {
        for descriptor in [false, true] {
            let mut effects = BoundedEffects::default();
            let mut app = if receive {
                let mut app = AppModel::Home(HomeScreen::new());
                app.update(Message::Next, &mut effects);
                assert_eq!(
                    effects.queue.pop_front(),
                    Some(SignerMessage::DeriveReceiveAddress { index: 0 })
                );
                app
            } else {
                AppModel::Lock(PinScreen::new())
            };

            for index in 0..4 {
                effects
                    .send(SignerMessage::DeriveReceiveAddress { index })
                    .unwrap();
            }
            let request_id = if descriptor { 21 } else { 42 };
            let (request, rejection) = if descriptor {
                (
                    Message::DescriptorReview { request_id },
                    SignerMessage::RejectDescriptor { request_id },
                )
            } else {
                (
                    psbt_review(request_id),
                    SignerMessage::RejectPsbt { request_id },
                )
            };
            app.update(request, &mut effects);

            assert_eq!(effects.refused.as_slice(), std::slice::from_ref(&rejection));
            assert!(effects.queue.iter().all(|message| !matches!(
                message,
                SignerMessage::ApprovePsbt { .. } | SignerMessage::ApproveDescriptor { .. }
            )));

            // This is an immediate snapshot, not an observation of a retry.
            effects.queue.pop_front();
            println!(
                "receive={receive} descriptor={descriptor}: rejection in queue immediately after freeing a slot: {}",
                effects.queue.contains(&rejection)
            );
        }
    }
}
