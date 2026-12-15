use alloc::{
    format,
    string::{String, ToString},
};
use buoyant::view::{padding::Edges, prelude::*, Spacer, Text, VStack, View};
use embedded_graphics::{mono_font::ascii::FONT_6X10, pixelcolor::BinaryColor};

use crate::{
    psbt::TransactionReview,
    signals::{Effects, Message, SignerMessage},
    ui::state::AppModel,
};

#[cfg(not(feature = "test-mode"))]
const HOME_HEADER: &str = "Pico Ledger";
#[cfg(feature = "test-mode")]
const HOME_HEADER: &str = "UNSAFE TEST MODE";

enum Phase {
    Idle(&'static str),
    Reviewing {
        request_id: u16,
        review: TransactionReview,
        page: usize,
    },
    Signing(u16),
    DescriptorConfirmation(u16),
    Exporting(u16),
}

pub struct HomeScreen {
    phase: Phase,
}

fn detail_pages(review: &TransactionReview) -> usize {
    review.sequences.len().div_ceil(2).max(1)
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
    } else if page < count + detail_pages(review) {
        let detail = page - count;
        rows[0] = "Testnet / BIP84".into();
        rows[1] = format!("v{} Lock {}", review.version, review.lock_time);
        rows[2] = format!("{} in SIGHASH_ALL", review.input_count);
        for (offset, sequence) in review.sequences.iter().skip(detail * 2).take(2).enumerate() {
            rows[3 + offset] = format!("Seq {} {}", detail * 2 + offset + 1, sequence);
        }
    } else if page == count + detail_pages(review) {
        rows[0] = "Transaction ID".into();
        for (row, chunk) in rows[1..5]
            .iter_mut()
            .zip(review.txid.to_string().as_bytes().chunks(16))
        {
            *row = core::str::from_utf8(chunk).unwrap_or("INVALID").into();
        }
    } else {
        rows = [
            if cfg!(feature = "test-mode") {
                "TEST Sign? (sat)"
            } else {
                "Sign? Amounts in sat"
            }
            .into(),
            format!("In {}", review.total_input_sat),
            format!("Out {}", review.total_output_sat),
            format!("Fee {}", review.fee_sat),
            "Both: Sign".into(),
            "L: Back".into(),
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
                "Export watch-only?".into(),
                "Host can see your".into(),
                "wallet addresses".into(),
                String::new(),
                "Both: Allow".into(),
                "L: Cancel".into(),
            ],
            phase => {
                let status = match phase {
                    Phase::Idle(status) => status,
                    Phase::Signing(_) => "Signing...",
                    Phase::Exporting(_) => "Exporting...",
                    _ => unreachable!(),
                };
                [
                    HOME_HEADER.into(),
                    status.into(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]
            }
        };
        let [a, b, c, d, e, f] = rows;
        VStack::new((
            Text::new(a, &FONT_6X10),
            Text::new(b, &FONT_6X10),
            Text::new(c, &FONT_6X10),
            Text::new(d, &FONT_6X10),
            Text::new(e, &FONT_6X10),
            Spacer::default(),
            Text::new(f, &FONT_6X10),
        ))
        .padding(Edges::Horizontal, 4)
        .padding(Edges::Vertical, 2)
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
                let final_page = review.outputs.len() + detail_pages(review) + 1;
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
            ) if *page == review.outputs.len() + detail_pages(review) + 1 => {
                if effects
                    .send(SignerMessage::ApprovePsbt {
                        request_id: *request_id,
                    })
                    .is_ok()
                {
                    self.phase = Phase::Signing(*request_id);
                }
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
