use super::layout::screen;
use alloc::{format, string::String};
use bitcoin::Sequence;
use buoyant::{
    layout::HorizontalAlignment,
    view::{Text, VStack, View},
};
use embedded_graphics::{mono_font::ascii::FONT_6X10, pixelcolor::BinaryColor};

use crate::{
    psbt::TransactionReview,
    signals::{Effects, Message, SignerMessage},
    ui::state::AppModel,
};

enum Phase {
    Idle(&'static str),
    Reviewing {
        request_id: u32,
        review: TransactionReview,
        page: usize,
    },
    Signing(u32),
    DescriptorConfirmation(u32),
    Exporting(u32),
}

pub struct HomeScreen {
    phase: Phase,
}

fn timing_and_replacement(review: &TransactionReview) -> &'static str {
    let sequences = || {
        review
            .sequences
            .iter()
            .copied()
            .map(Sequence::from_consensus)
    };
    let absolute_lock =
        review.lock_time != 0 && sequences().any(|sequence| sequence.enables_absolute_lock_time());
    let relative_lock = review.version >= 2
        && sequences().any(|sequence| {
            sequence.is_relative_lock_time() && sequence.to_consensus_u32() & 0xffff != 0
        });
    let replacement = sequences().any(|sequence| sequence.is_rbf());
    match (absolute_lock || relative_lock, replacement) {
        (true, true) => "Lock + replacement",
        (true, false) => "Time lock set",
        (false, true) => "Signals replacement",
        (false, false) => "",
    }
}

fn review_rows(review: &TransactionReview, page: usize) -> [String; 6] {
    let count = review.outputs.len();
    let mut rows = core::array::from_fn(|_| String::new());
    let footer = if page == 0 {
        "L:Cancel  R:Next"
    } else {
        "L:Back  R:Next"
    };
    rows[5] = footer.into();
    if let Some(output) = review.outputs.get(page) {
        let kind = if output.is_change {
            "Change"
        } else {
            "Recipient"
        };
        rows[0] = format!("{kind} {}/{count}", page + 1);
        rows[1] = format!("{} sat", output.amount_sat);
        for (row, chunk) in rows[2..5]
            .iter_mut()
            .zip(output.address.as_bytes().chunks(20))
        {
            *row = core::str::from_utf8(chunk).unwrap_or("INVALID").into();
        }
    } else {
        let sent: u64 = review
            .outputs
            .iter()
            .filter(|output| !output.is_change)
            .map(|output| output.amount_sat)
            .sum();
        rows = [
            "Sign (sat)".into(),
            "Bitcoin Testnet".into(),
            format!("Pay {sent}"),
            format!("Fee {}", review.fee_sat),
            timing_and_replacement(review).into(),
            "L: Back  Both: Sign".into(),
        ];
    }
    rows
}

impl HomeScreen {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle("Waiting for USB"),
        }
    }

    pub(crate) fn awaiting_approval(&self) -> bool {
        matches!(
            self.phase,
            Phase::Reviewing { .. } | Phase::DescriptorConfirmation(_)
        )
    }

    pub fn view(&self) -> impl View<BinaryColor, AppModel> + use<> {
        let rows = match &self.phase {
            Phase::Reviewing { review, page, .. } => review_rows(review, *page),
            Phase::DescriptorConfirmation(_) => [
                "Watch-only".into(),
                "Host can see your".into(),
                "wallet addresses".into(),
                "Share wallet?".into(),
                String::new(),
                "L: No  Both: Allow".into(),
            ],
            phase => {
                let status = match phase {
                    Phase::Idle(status) => status,
                    Phase::Signing(_) => "Signing...",
                    Phase::Exporting(_) => "Exporting...",
                    _ => unreachable!(),
                };
                [
                    "Testnet".into(),
                    status.into(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]
            }
        };
        let [title, a, b, c, d, controls] = rows;
        screen(
            title,
            VStack::new((
                Text::new(a, &FONT_6X10),
                Text::new(b, &FONT_6X10),
                Text::new(c, &FONT_6X10),
                Text::new(d, &FONT_6X10),
            ))
            .with_alignment(HorizontalAlignment::Leading),
            controls,
        )
    }

    pub fn update(&mut self, message: Message, effects: &mut impl Effects) -> Option<AppModel> {
        match (&mut self.phase, message) {
            (Phase::Idle(_), Message::PsbtReview { request_id, review }) => {
                self.phase = Phase::Reviewing {
                    request_id,
                    review,
                    page: 0,
                };
            }
            (Phase::Reviewing { review, page, .. }, Message::Next) => {
                let final_page = review.outputs.len();
                *page = (*page + 1).min(final_page);
            }
            (
                Phase::Reviewing {
                    request_id, page, ..
                },
                Message::Back,
            ) => {
                if *page > 0 {
                    *page -= 1;
                } else if effects
                    .send(SignerMessage::RejectPsbt {
                        request_id: *request_id,
                    })
                    .is_ok()
                {
                    self.phase = Phase::Idle("Transaction rejected");
                }
            }
            (
                Phase::Reviewing {
                    request_id,
                    review,
                    page,
                },
                Message::Select,
            ) if *page == review.outputs.len() => {
                if effects
                    .send(SignerMessage::ApprovePsbt {
                        request_id: *request_id,
                    })
                    .is_ok()
                {
                    self.phase = Phase::Signing(*request_id);
                }
            }
            (
                Phase::Reviewing { request_id: id, .. }
                | Phase::Signing(id)
                | Phase::DescriptorConfirmation(id)
                | Phase::Exporting(id),
                Message::UsbCancelled { request_id },
            ) if *id == request_id => {
                self.phase = Phase::Idle("USB request ended");
            }
            (Phase::Signing(id), Message::PsbtSigned { request_id }) if *id == request_id => {
                self.phase = Phase::Idle("Signed PSBT sent");
            }
            (Phase::Signing(id), Message::PsbtFailed { request_id, error })
                if *id == request_id =>
            {
                self.phase = Phase::Idle(error);
            }
            (Phase::Idle(_), Message::PsbtFailed { error, .. }) => {
                self.phase = Phase::Idle(error);
            }
            (Phase::Idle(_), Message::DescriptorReview { request_id }) => {
                self.phase = Phase::DescriptorConfirmation(request_id);
            }
            (Phase::DescriptorConfirmation(id), Message::Select) => {
                if effects
                    .send(SignerMessage::ApproveDescriptor { request_id: *id })
                    .is_ok()
                {
                    self.phase = Phase::Exporting(*id);
                }
            }
            (Phase::DescriptorConfirmation(id), Message::Back) => {
                if effects
                    .send(SignerMessage::RejectDescriptor { request_id: *id })
                    .is_ok()
                {
                    self.phase = Phase::Idle("Export rejected");
                }
            }
            (Phase::Exporting(id), Message::DescriptorFinished { request_id, status })
                if *id == request_id =>
            {
                self.phase = Phase::Idle(status);
            }
            _ => {}
        }
        None
    }
}

impl Default for HomeScreen {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitcoin::{hashes::Hash, Txid};

    #[test]
    fn confirmation_reports_lock_conditions_and_replacement() {
        let mut review = TransactionReview {
            txid: Txid::all_zeros(),
            version: 2,
            lock_time: 100,
            input_count: 1,
            sequences: alloc::vec![u32::MAX],
            total_input_sat: 100,
            total_output_sat: 90,
            fee_sat: 10,
            outputs: alloc::vec![],
        };
        assert_eq!(timing_and_replacement(&review), "");
        review.sequences[0] = Sequence::ENABLE_LOCKTIME_NO_RBF.to_consensus_u32();
        assert_eq!(timing_and_replacement(&review), "Time lock set");
        review.lock_time = 0;
        review.sequences[0] = Sequence::ENABLE_RBF_NO_LOCKTIME.to_consensus_u32();
        assert_eq!(timing_and_replacement(&review), "Signals replacement");
        review.sequences[0] = 4;
        assert_eq!(timing_and_replacement(&review), "Lock + replacement");
        review.version = 1;
        assert_eq!(timing_and_replacement(&review), "Signals replacement");
    }
}
