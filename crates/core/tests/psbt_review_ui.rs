use bitcoin::{hashes::Hash, Address, Network, ScriptBuf, Sequence, Txid, WPubkeyHash};
use pico_ledger_core::{
    psbt::{ReviewedOutput, TransactionReview, MAX_OUTPUTS},
    signals::{CommandQueueFull, Effects, Message, SignerMessage},
    ui::{screen::Screen, screens::home_screen::HomeScreen, state::AppModel},
};

const ADDRESS: &str = "tb1qwnf2mr9y246q5ttkjyy5y302era3frexsn7s26";
const MAX_MONEY: u64 = 21_000_000 * 100_000_000;

#[derive(Default)]
struct Commands {
    sent: Vec<SignerMessage>,
    full: bool,
}

impl Effects for Commands {
    fn send(&mut self, message: SignerMessage) -> Result<(), CommandQueueFull> {
        if self.full {
            Err(CommandQueueFull)
        } else {
            self.sent.push(message);
            Ok(())
        }
    }
}

fn fixture(count: usize) -> TransactionReview {
    TransactionReview {
        txid: Txid::all_zeros(),
        version: 2,
        lock_time: 0,
        input_count: 1,
        sequences: vec![u32::MAX],
        total_input_sat: 90_000 * count as u64 + 1_000,
        total_output_sat: 90_000 * count as u64,
        fee_sat: 1_000,
        outputs: (0..count)
            .map(|index| ReviewedOutput {
                address: ADDRESS.into(),
                amount_sat: 90_000,
                is_change: index + 1 == count,
            })
            .collect(),
    }
}

fn open(review: TransactionReview) -> (AppModel, Commands) {
    let mut app = AppModel::Home(HomeScreen::new());
    let mut effects = Commands::default();
    app.update(
        Message::PsbtReview {
            request_id: 7,
            review,
        },
        &mut effects,
    );
    (app, effects)
}

fn lines(screen: &Screen) -> Vec<&str> {
    screen
        .lines
        .iter()
        .flatten()
        .map(|line| line.text.as_ref())
        .filter(|text| !text.is_empty())
        .collect()
}

#[test]
fn every_output_pair_is_distinct_and_reviewable_in_both_directions() {
    for count in 1..=MAX_OUTPUTS {
        let (mut app, mut effects) = open(fixture(count));
        let mut pages = Vec::new();
        for number in 1..=count {
            let kind = if number == count {
                "Change"
            } else {
                "Recipient"
            };
            let amount = app.screen();
            assert_eq!(amount.title, format!("{kind} {number}/{count} Amount"));
            assert_eq!(lines(&amount), ["90,000", "sat"]);
            assert!(!amount.hold_to_sign);
            pages.push(amount);
            app.update(Message::Next, &mut effects);
            let address = app.screen();
            assert_eq!(address.title, format!("{kind} {number}/{count} Addr"));
            let rows = lines(&address);
            assert_eq!(
                rows,
                ["tb1qwnf 2mr9y24", "6q5ttkj yy5y302", "era3fre xsn7s26"]
            );
            assert_eq!(rows.concat().replace(' ', ""), ADDRESS);
            assert!(!address.hold_to_sign);
            pages.push(address);
            app.update(Message::Next, &mut effects);
        }
        let fee = app.screen();
        assert_eq!(lines(&fee), ["1,000", "sat"]);
        pages.push(fee);
        app.update(Message::Next, &mut effects);
        let final_page = app.screen();
        assert!(final_page.hold_to_sign);
        assert_eq!(final_page.title, "Confirm - Testnet");
        let expected = [
            "0", "90,000", "180,000", "270,000", "360,000", "450,000", "540,000", "630,000",
        ];
        assert_eq!(
            lines(&final_page),
            [
                format!("Pay {} sat", expected[count - 1]),
                "Fee 1,000 sat".into()
            ]
        );
        app.update(Message::Next, &mut effects);
        assert!(app.screen() == final_page);
        for page in pages.into_iter().rev() {
            app.update(Message::Back, &mut effects);
            assert!(app.screen() == page);
            app.update(Message::ConfirmSignHold, &mut effects);
        }
        assert!(effects.sent.is_empty());
        app.update(Message::Back, &mut effects);
        assert_eq!(effects.sent, [SignerMessage::RejectPsbt { request_id: 7 }]);
    }
}

#[test]
fn each_amount_is_paired_with_its_own_address_in_both_directions() {
    let outputs = [
        (1, 12_345, "12,345"),
        (2, 67_890, "67,890"),
        (3, 4_567, "4,567"),
    ]
    .map(|(byte, amount, grouped)| {
        let hash = WPubkeyHash::from_byte_array([byte; 20]);
        let script = ScriptBuf::new_p2wpkh(&hash);
        let address = Address::from_script(&script, Network::Testnet).unwrap();
        (address.to_string(), amount, grouped)
    });
    let mut review = fixture(outputs.len());
    for (output, (address, amount, _)) in review.outputs.iter_mut().zip(&outputs) {
        output.address.clone_from(address);
        output.amount_sat = *amount;
    }
    review.total_output_sat = outputs.iter().map(|(_, amount, _)| amount).sum();
    review.total_input_sat = review.total_output_sat + review.fee_sat;
    let (mut app, mut effects) = open(review);

    let check_amount = |app: &AppModel, grouped: &str| {
        assert_eq!(lines(&app.screen()), [grouped, "sat"]);
    };
    let check_address = |app: &AppModel, address: &str| {
        assert_eq!(lines(&app.screen()).concat().replace(' ', ""), address);
    };

    for (address, _, grouped) in &outputs {
        check_amount(&app, grouped);
        app.update(Message::Next, &mut effects);
        check_address(&app, address);
        app.update(Message::Next, &mut effects);
    }
    assert_eq!(lines(&app.screen()), ["1,000", "sat"]);

    for (address, _, grouped) in outputs.iter().rev() {
        app.update(Message::Back, &mut effects);
        check_address(&app, address);
        app.update(Message::Back, &mut effects);
        check_amount(&app, grouped);
    }
}

#[test]
fn notices_are_mandatory_when_present_and_describe_the_signals() {
    let final_sequence = Sequence::MAX.to_consensus_u32();
    let lock_only = Sequence::ENABLE_LOCKTIME_NO_RBF.to_consensus_u32();
    let replace_only = Sequence::ENABLE_RBF_NO_LOCKTIME.to_consensus_u32();
    for (version, lock_time, sequence, notices) in [
        (2, 1, final_sequence, &[][..]),
        (2, 0, lock_only, &[][..]),
        (2, 1, lock_only, &["Absolute lock set"][..]),
        (2, 0, replace_only, &["Signals replacement"][..]),
        (
            2,
            1,
            replace_only,
            &["Absolute lock set", "Signals replacement"][..],
        ),
        (2, 0, 0, &["Signals replacement"][..]),
        (2, 0, 4, &["Relative lock set", "Signals replacement"][..]),
        (
            2,
            1,
            4,
            &[
                "Absolute lock set",
                "Relative lock set",
                "Signals replacement",
            ][..],
        ),
        (1, 0, 4, &["Signals replacement"][..]),
    ] {
        let mut review = fixture(1);
        review.version = version;
        review.lock_time = lock_time;
        review.sequences[0] = sequence;
        let (mut app, mut effects) = open(review);
        for _ in 0..3 {
            app.update(Message::Next, &mut effects);
        }
        if !notices.is_empty() {
            let page = app.screen();
            assert_eq!(page.title, "Transaction notices");
            assert_eq!(lines(&page), notices);
            app.update(Message::ConfirmSignHold, &mut effects);
            assert!(effects.sent.is_empty());
            app.update(Message::Next, &mut effects);
        }
        assert!(app.screen().hold_to_sign);
    }
}

#[test]
fn amounts_and_fee_preserve_every_digit_and_unit() {
    let amounts = [
        (0, "0"),
        (9_999_999, "9,999,999"),
        (99_999_999, "99,999,999"),
        (999_999_999_999, "999,999,999,999"),
        (1_000_000_000_000, "1,000,000,000,000"),
        (MAX_MONEY, "2,100,000,000,000,000"),
    ];
    for (sats, formatted) in amounts {
        let mut review = fixture(1);
        review.total_input_sat = MAX_MONEY;
        review.total_output_sat = sats;
        review.outputs[0].is_change = false;
        review.outputs[0].amount_sat = sats;
        review.fee_sat = MAX_MONEY - sats;
        let (mut app, mut effects) = open(review);
        let amount = app.screen();
        let mut rows = lines(&amount);
        assert_eq!(rows.pop(), Some("sat"));
        assert_eq!(rows.concat(), formatted);
        assert!(rows.iter().all(|row| row.len() <= 15));
        for _ in 0..2 {
            app.update(Message::Next, &mut effects);
        }
        let fee = app.screen();
        let mut rows = lines(&fee);
        assert_eq!(rows.pop(), Some("sat"));
        assert_eq!(
            rows.concat().replace(',', ""),
            (MAX_MONEY - sats).to_string()
        );
        app.update(Message::Next, &mut effects);
        let confirmation = app.screen();
        let rows = lines(&confirmation);
        assert_eq!(rows[0], "Payment (sat)");
        assert_eq!(rows[1], formatted);
        assert_eq!(rows[2], "Fee (sat)");
        assert_eq!(rows[3].replace(',', ""), (MAX_MONEY - sats).to_string());
        assert!(rows.iter().all(|row| row.len() <= 24));
    }
}

#[test]
fn undisplayable_output_never_reaches_approval() {
    for address in [
        "tb1qtoo_short",
        "tb1qwnf2mr9y246q5ttkjyy5y302era3frexsn7s26longer",
        "tb1qwnf2mr9y246q5ttkjyy5y302era3fréxsn7s2",
    ] {
        let mut review = fixture(2);
        review.outputs[1].address = address.into();
        let (mut app, mut effects) = open(review);
        for _ in 0..8 {
            app.update(Message::Next, &mut effects);
            app.update(Message::ConfirmSignHold, &mut effects);
        }
        assert!(effects.sent.is_empty());
        assert_eq!(app.screen().title, "Review unavailable");
        assert!(!app.screen().hold_to_sign);
        app.update(Message::Back, &mut effects);
        assert_eq!(effects.sent, [SignerMessage::RejectPsbt { request_id: 7 }]);
    }
}

#[test]
fn approval_does_not_change_request_and_queue_failure_allows_cancel() {
    let (mut app, mut effects) = open(fixture(1));
    for _ in 0..3 {
        app.update(Message::Next, &mut effects);
    }
    let confirmation = app.screen();
    assert!(confirmation.hold_to_sign);
    app.update(
        Message::PsbtReview {
            request_id: 8,
            review: fixture(2),
        },
        &mut effects,
    );
    app.update(Message::UsbCancelled { request_id: 8 }, &mut effects);
    effects.full = true;
    app.update(Message::ConfirmSignHold, &mut effects);
    assert!(effects.sent.is_empty());
    assert!(app.screen() == confirmation);
    for _ in 0..4 {
        app.update(Message::Back, &mut effects);
    }
    assert_eq!(app.screen().title, "Change 1/1 Amount");
    effects.full = false;
    app.update(Message::Back, &mut effects);
    assert_eq!(effects.sent, [SignerMessage::RejectPsbt { request_id: 7 }]);
}

#[test]
fn lock_and_usb_cancellation_discard_current_review() {
    for lock in [false, true] {
        let (mut app, mut effects) = open(fixture(1));
        for _ in 0..3 {
            app.update(Message::Next, &mut effects);
        }
        assert!(app.screen().hold_to_sign);
        app.update(
            if lock {
                Message::Lock
            } else {
                Message::UsbCancelled { request_id: 7 }
            },
            &mut effects,
        );
        app.update(Message::ConfirmSignHold, &mut effects);
        assert!(!app.screen().hold_to_sign);
        if lock {
            assert!(matches!(app, AppModel::Lock(_)));
            assert_eq!(effects.sent, [SignerMessage::Lock]);
        } else {
            assert!(matches!(app, AppModel::Home(_)));
            assert!(effects.sent.is_empty());
        }
    }
}
