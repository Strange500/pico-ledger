use alloc::{format, string::String};
use bitcoin::Sequence;

use crate::{
    psbt::{TransactionReview, MAX_OUTPUTS},
    ui::screen::{Line, Screen},
};

// The current signer policy only accepts testnet P2WPKH outputs. Display all
// 42 characters in three rows of two seven-character groups.
const GROUP_CHARS: usize = 7;
const ROW_CHARS: usize = GROUP_CHARS * 2;
const ADDRESS_CHARS: usize = ROW_CHARS * 3;
const NEXT: &str = "L:Back          R:Next";
const CANCEL: &str = "L:Cancel        R:Next";

pub(super) struct PsbtReview {
    review: TransactionReview,
    page: usize,
    status: TimingAndReplacement,
}

struct TimingAndReplacement {
    absolute_lock: bool,
    relative_lock: bool,
    replacement: bool,
}

impl TimingAndReplacement {
    fn new(review: &TransactionReview) -> Self {
        let sequences = || {
            review
                .sequences
                .iter()
                .copied()
                .map(Sequence::from_consensus)
        };
        Self {
            absolute_lock: review.lock_time != 0
                && sequences().any(|sequence| sequence.enables_absolute_lock_time()),
            relative_lock: review.version >= 2
                && sequences().any(|sequence| {
                    sequence.is_relative_lock_time() && sequence.to_consensus_u32() & 0xffff != 0
                }),
            replacement: sequences().any(|sequence| sequence.is_rbf()),
        }
    }

    fn show(&self) -> bool {
        self.absolute_lock || self.relative_lock || self.replacement
    }

    fn screen(&self) -> Screen {
        let mut notices = [
            self.absolute_lock.then_some("Absolute lock set"),
            self.relative_lock.then_some("Relative lock set"),
            self.replacement.then_some("Signals replacement"),
        ]
        .into_iter()
        .flatten();
        Screen::new(
            "Transaction notices",
            core::array::from_fn::<_, 3, _>(|_| Line::text(notices.next().unwrap_or(""))),
            NEXT,
        )
        .full_title()
        .left_aligned()
        .paged()
    }
}

impl PsbtReview {
    pub(super) fn new(review: TransactionReview) -> Option<Self> {
        // If the signer policy changes, refuse to approve an output whose
        // address cannot be shown completely with this layout.
        if !(1..=MAX_OUTPUTS).contains(&review.outputs.len())
            || review
                .outputs
                .iter()
                .any(|output| !displayable_address(&output.address))
        {
            return None;
        }
        let status = TimingAndReplacement::new(&review);
        Some(Self {
            review,
            page: 0,
            status,
        })
    }

    pub(super) fn next(&mut self) {
        if !self.can_sign() {
            self.page += 1;
        }
    }

    /// Return true when the current page can be cancelled rather than left.
    pub(super) fn back(&mut self) -> bool {
        if self.page == 0 {
            true
        } else {
            self.page -= 1;
            false
        }
    }

    pub(super) fn can_sign(&self) -> bool {
        self.page == self.fee_page() + 1 + usize::from(self.status.show())
    }

    fn fee_page(&self) -> usize {
        self.review.outputs.len() * 2
    }

    pub(super) fn screen(&self) -> Screen {
        if self.can_sign() {
            return self.confirmation();
        }
        if self.page == self.fee_page() {
            return amount_screen("Transaction fee".into(), self.review.fee_sat, NEXT);
        }
        if self.page > self.fee_page() {
            return self.status.screen();
        }
        let index = self.page / 2;
        let count = self.review.outputs.len();
        let output = &self.review.outputs[index];
        let kind = if output.is_change {
            "Change"
        } else {
            "Recipient"
        };
        let number = index + 1;
        if self.page.is_multiple_of(2) {
            let controls = if self.page == 0 { CANCEL } else { NEXT };
            amount_screen(
                format!("{kind} {number}/{count} Amount"),
                output.amount_sat,
                controls,
            )
        } else {
            Screen::new(
                format!("{kind} {number}/{count} Addr"),
                address_rows(&output.address).map(Line::wide),
                NEXT,
            )
            .full_title()
            .left_aligned()
            .paged()
        }
    }

    fn confirmation(&self) -> Screen {
        // Validation bounds the sum of all outputs. Verified change does not
        // count towards the amount paid to recipients.
        let sent = self
            .review
            .outputs
            .iter()
            .filter(|output| !output.is_change)
            .map(|output| output.amount_sat)
            .sum();
        let pay = grouped_sats(sent);
        let fee = grouped_sats(self.review.fee_sat);
        const TITLE: &str = "Confirm - Testnet";
        const HOLD: &str = "L:Back Hold both to sign";
        let pay_inline = format!("Pay {pay} sat");
        let fee_inline = format!("Fee {fee} sat");
        let screen = if pay_inline.len().max(fee_inline.len()) <= 20 {
            Screen::new(
                TITLE,
                [Line::wide(pay_inline), Line::wide(fee_inline)],
                HOLD,
            )
        } else {
            // Four rows leave room for every digit even at the money limit.
            Screen::new(
                TITLE,
                [
                    Line::text("Payment (sat)"),
                    Line::text(pay),
                    Line::text("Fee (sat)"),
                    Line::text(fee),
                ],
                HOLD,
            )
        };
        screen.full_title().left_aligned().hold_to_sign()
    }
}

pub(super) fn unavailable_screen() -> Screen {
    Screen::new(
        "Review unavailable",
        [Line::text("Cannot show outputs")],
        "L:Cancel",
    )
    .full_title()
    .left_aligned()
}

fn displayable_address(address: &str) -> bool {
    address.len() == ADDRESS_CHARS
        && address.starts_with("tb1q")
        && address
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

fn address_rows(address: &str) -> [String; 3] {
    core::array::from_fn(|row| {
        let start = row * ROW_CHARS;
        let middle = start + GROUP_CHARS;
        format!(
            "{} {}",
            &address[start..middle],
            &address[middle..start + ROW_CHARS]
        )
    })
}

fn grouped_sats(sats: u64) -> String {
    let digits = format!("{sats}");
    let mut grouped = String::new();
    for (index, digit) in digits.bytes().enumerate() {
        if index != 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(char::from(digit));
    }
    grouped
}

fn amount_screen(title: String, sats: u64, controls: &'static str) -> Screen {
    let amount = grouped_sats(sats);
    let screen = if amount.len() <= 15 {
        Screen::new(
            title,
            [Line::prominent(amount), Line::wide("sat")],
            controls,
        )
    } else {
        // Break after a separator, so the two rows read as one number.
        let split = amount[..12].rfind(',').unwrap() + 1;
        Screen::new(
            title,
            [
                Line::wide(String::from(&amount[..split])),
                Line::wide(String::from(&amount[split..])),
                Line::wide("sat"),
            ],
            controls,
        )
    };
    screen.full_title().left_aligned().paged()
}
