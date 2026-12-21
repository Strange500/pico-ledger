#![cfg(feature = "oled")]

use std::{env, fs, path::PathBuf};

use bitcoin::{hashes::Hash, Txid};
use embedded_graphics::{
    framebuffer::Framebuffer,
    geometry::Point,
    image::GetPixel,
    pixelcolor::{
        raw::{LittleEndian, RawU1},
        BinaryColor,
    },
};
use pico_ledger_core::{
    psbt::{ReviewedOutput, TransactionReview},
    signals::{CommandQueueFull, Effects, Message, SignerMessage},
    ui::{
        oled::{self, Animation},
        screen::{Screen, SIGN_HOLD_MS},
        screens::{
            home_screen::HomeScreen,
            init_screen::InitScreen,
            loading_screen::{LoadingReason, LoadingScreen},
            pin_screen::PinScreen,
            seed_phrase_screen::SeedPhraseScreen,
        },
        state::AppModel,
    },
};

const RECIPIENT: &str = "tb1qwnf2mr9y246q5ttkjyy5y302era3frexsn7s26";
const CHANGE: &str = "tb1qmkeqzr4mxnhpzayzwgxllg6jjs5w5ej0kyhwnp";
enum Capture<'a> {
    Still,
    Animated(Animation, u64),
    Transition(&'a Screen, Animation, u64),
}
type Frame = Framebuffer<BinaryColor, RawU1, LittleEndian, 128, 64, 1024>;

struct TestEffects;

impl Effects for TestEffects {
    fn send(&mut self, _: SignerMessage) -> Result<(), CommandQueueFull> {
        Ok(())
    }
}

fn bitmap(app: &AppModel, capture: Capture) -> Vec<u8> {
    let mut frame = Frame::new();
    let screen = app.screen();
    match capture {
        Capture::Still => oled::draw(&mut frame, &screen),
        Capture::Animated(animation, elapsed) => {
            oled::draw_at(&mut frame, &screen, Some((animation, elapsed)))
        }
        Capture::Transition(previous, animation, elapsed) => {
            oled::draw_transition(&mut frame, previous, &screen, animation, elapsed)
        }
    }
    .unwrap();

    // PBM uses the most significant bit for the leftmost pixel and 1 for
    // black. The snapshot shows lit OLED pixels as white.
    let mut bytes = b"P4\n128 64\n".to_vec();
    for y in 0..64 {
        for column in 0..16 {
            let mut byte = 0;
            for bit in 0..8 {
                let off = frame.pixel(Point::new(column * 8 + bit, y)) == Some(BinaryColor::Off);
                byte |= u8::from(off) << (7 - bit);
            }
            bytes.push(byte);
        }
    }
    bytes
}

fn for_each_screen(mut check: impl FnMut(&str, &AppModel, Capture<'_>)) {
    let mut effects = TestEffects;
    let mut app = AppModel::Init(InitScreen::new());
    check("welcome", &app, Capture::Still);
    check(
        "unlock-error",
        &AppModel::Lock(PinScreen::with_error()),
        Capture::Still,
    );
    app.update(Message::Next, &mut effects);
    check("set-code", &app, Capture::Still);

    let mut regtest = AppModel::Home(HomeScreen::new());
    regtest.update(Message::Back, &mut effects);
    regtest.update(Message::Next, &mut effects);
    check("network-regtest", &regtest, Capture::Still);
    regtest.update(Message::Select, &mut effects);
    regtest.update(Message::Next, &mut effects);
    regtest.update(
        Message::ReceiveAddress {
            index: 0,
            result: Ok(CHANGE.into()),
        },
        &mut effects,
    );
    check("regtest-receive", &regtest, Capture::Still);
    regtest.update(Message::Select, &mut effects);
    regtest.update(
        Message::PsbtReview {
            request_id: 3,
            review: fixture(),
        },
        &mut effects,
    );
    check("regtest-recipient", &regtest, Capture::Still);
    regtest.update(Message::Next, &mut effects);
    check("regtest-recipient-address", &regtest, Capture::Still);

    if cfg!(feature = "test-mode") {
        let mut app = AppModel::Home(HomeScreen::new());
        app.update(
            Message::PsbtReview {
                request_id: 2,
                review: fixture(),
            },
            &mut effects,
        );
        check("review-recipient", &app, Capture::Still);
        app.update(Message::Next, &mut effects);
        check("review-recipient-address", &app, Capture::Still);
        return;
    }

    let mut app = AppModel::Init(InitScreen::new());
    app.update(Message::Back, &mut effects);
    check("restore", &app, Capture::Still);

    let mut words = ["abandon"; 24];
    words[23] = "art";
    let mut app = AppModel::SeedPhrase(SeedPhraseScreen::new(words));
    check("backup", &app, Capture::Still);
    for _ in 0..8 {
        app.update(Message::Next, &mut effects);
    }
    check("backup-check", &app, Capture::Still);
    check(
        "storage-unavailable",
        &AppModel::Loading(LoadingScreen::new(LoadingReason::StorageFault)),
        Capture::Still,
    );

    let mut app = AppModel::Home(HomeScreen::new());
    check("home", &app, Capture::Still);
    app.update(Message::Next, &mut effects);
    check("receive-wait", &app, Capture::Still);
    app.update(
        Message::ReceiveAddress {
            index: 0,
            result: Ok(CHANGE.into()),
        },
        &mut effects,
    );
    check("receive", &app, Capture::Still);
    app.update(Message::Select, &mut effects);
    app.update(Message::DescriptorReview { request_id: 1 }, &mut effects);
    check("descriptor", &app, Capture::Still);
    app.update(Message::Back, &mut effects);
    app.update(
        Message::PsbtReview {
            request_id: 2,
            review: fixture(),
        },
        &mut effects,
    );
    check("review-recipient", &app, Capture::Still);
    let recipient = app.screen();
    app.update(Message::Next, &mut effects);
    let address = app.screen();
    check(
        "review-slide-left",
        &app,
        Capture::Transition(&recipient, Animation::SlideLeft, 96),
    );
    app.update(Message::Back, &mut effects);
    check(
        "review-slide-right",
        &app,
        Capture::Transition(&address, Animation::SlideRight, 96),
    );
    for name in [
        "review-recipient-address",
        "review-change",
        "review-change-address",
        "review-fee",
        "review-notices",
    ] {
        app.update(Message::Next, &mut effects);
        check(name, &app, Capture::Still);
    }
    let notices = app.screen();
    app.update(Message::Next, &mut effects);
    check("review-confirm", &app, Capture::Still);
    check(
        "review-slide-up",
        &app,
        Capture::Transition(&notices, Animation::SlideUp, 128),
    );
    check(
        "review-hold-mid",
        &app,
        Capture::Animated(Animation::Hold, SIGN_HOLD_MS / 2),
    );
    check(
        "review-hold-full",
        &app,
        Capture::Animated(Animation::Hold, SIGN_HOLD_MS),
    );
    app.update(Message::ConfirmSignHold, &mut effects);
    assert!(!app.screen().success_mark);
    check("signing-wait", &app, Capture::Still);
    app.update(Message::PsbtSigned { request_id: 2 }, &mut effects);
    assert!(app.screen().success_mark);
    check(
        "signed-start",
        &app,
        Capture::Animated(Animation::Success, 0),
    );
    check(
        "signed-mid",
        &app,
        Capture::Animated(Animation::Success, 200),
    );
    check("signed", &app, Capture::Still);
    app.update(Message::Next, &mut effects);
    assert_eq!(app.screen().title, "Testnet");
    assert!(!app.screen().success_mark);

    const MAX_MONEY: u64 = 21_000_000 * 100_000_000;
    for (pay, fee, name) in [
        (MAX_MONEY, 0, "review-large-pay"),
        (0, MAX_MONEY, "review-large-fee"),
    ] {
        let mut review = fixture();
        review.outputs.truncate(1);
        review.outputs[0].amount_sat = pay;
        review.total_input_sat = MAX_MONEY;
        review.total_output_sat = pay;
        review.fee_sat = fee;
        review.lock_time = 0;
        review.sequences[0] = u32::MAX;
        let mut app = AppModel::Home(HomeScreen::new());
        app.update(
            Message::PsbtReview {
                request_id: 3,
                review,
            },
            &mut effects,
        );
        if pay != 0 {
            check("review-large-amount", &app, Capture::Still);
        }
        app.update(Message::Next, &mut effects);
        app.update(Message::Next, &mut effects);
        if fee != 0 {
            check("review-large-fee-page", &app, Capture::Still);
        }
        app.update(Message::Next, &mut effects);
        assert!(app.screen().hold_to_sign);
        check(name, &app, Capture::Still);
    }
}

fn fixture() -> TransactionReview {
    TransactionReview {
        txid: Txid::all_zeros(),
        version: 2,
        lock_time: 300_000,
        input_count: 1,
        sequences: vec![0xffff_fffd],
        total_input_sat: 100_000,
        total_output_sat: 99_000,
        fee_sat: 1_000,
        outputs: vec![
            ReviewedOutput {
                address: RECIPIENT.into(),
                amount_sat: 90_000,
                is_change: false,
            },
            ReviewedOutput {
                address: CHANGE.into(),
                amount_sat: 9_000,
                is_change: true,
            },
        ],
    }
}

#[test]
fn rendered_screens_match_their_reference_bitmaps() {
    let mode = if cfg!(feature = "test-mode") {
        "demo"
    } else {
        "regular"
    };
    let references = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/oled_snapshots")
        .join(mode);
    let update = env::var("UPDATE_OLED_SNAPSHOTS").as_deref() == Ok("1");
    let output = env::var_os("OLED_SNAPSHOT_OUTPUT").map(|path| PathBuf::from(path).join(mode));
    if update {
        fs::create_dir_all(&references).unwrap();
    }
    if let Some(output) = &output {
        fs::create_dir_all(output).unwrap();
    }

    let mut changed = Vec::new();
    for_each_screen(|name, app, animation| {
        let filename = format!("{name}.pbm");
        let path = references.join(&filename);
        let actual = bitmap(app, animation);
        if update {
            fs::write(&path, &actual).unwrap();
        }
        if let Some(output) = &output {
            fs::write(output.join(&filename), &actual).unwrap();
        }
        if !matches!(fs::read(&path), Ok(expected) if expected == actual) {
            changed.push(filename);
        }
    });
    assert!(
        changed.is_empty(),
        "OLED frames differ in {mode}: {changed:?}. Set OLED_SNAPSHOT_OUTPUT to inspect the actual frames."
    );
}
