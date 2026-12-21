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
        oled,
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
type Frame = Framebuffer<BinaryColor, RawU1, LittleEndian, 128, 64, 1024>;

struct TestEffects;

impl Effects for TestEffects {
    fn send(&mut self, _: SignerMessage) -> Result<(), CommandQueueFull> {
        Ok(())
    }
}

fn bitmap(app: &AppModel, elapsed_ms: u64) -> Vec<u8> {
    let mut frame = Frame::new();
    oled::draw_at(&mut frame, &app.screen(), elapsed_ms).unwrap();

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

fn for_each_screen(mut check: impl FnMut(&str, &AppModel, u64)) {
    let mut still = |name, app: &AppModel| check(name, app, oled::SUCCESS_DURATION_MS);
    let mut effects = TestEffects;
    let mut app = AppModel::Init(InitScreen::new());
    still("welcome", &app);
    still("unlock-error", &AppModel::Lock(PinScreen::with_error()));
    app.update(Message::Next, &mut effects);
    still("set-code", &app);

    // The test build has distinct branding and setup copy. The rest of the
    // screen layouts are exercised in the regular build.
    if cfg!(feature = "test-mode") {
        return;
    }

    let mut app = AppModel::Init(InitScreen::new());
    app.update(Message::Back, &mut effects);
    still("restore", &app);

    let mut words = ["abandon"; 24];
    words[23] = "art";
    let mut app = AppModel::SeedPhrase(SeedPhraseScreen::new(words));
    still("backup", &app);
    for _ in 0..8 {
        app.update(Message::Next, &mut effects);
    }
    still("backup-check", &app);
    still(
        "storage-unavailable",
        &AppModel::Loading(LoadingScreen::new(LoadingReason::StorageFault)),
    );

    let mut app = AppModel::Home(HomeScreen::new());
    still("home", &app);
    app.update(Message::Next, &mut effects);
    app.update(
        Message::ReceiveAddress {
            index: 0,
            result: Ok(CHANGE.into()),
        },
        &mut effects,
    );
    still("receive", &app);
    app.update(Message::Select, &mut effects);
    app.update(Message::DescriptorReview { request_id: 1 }, &mut effects);
    still("descriptor", &app);
    app.update(Message::Back, &mut effects);
    app.update(
        Message::PsbtReview {
            request_id: 2,
            review: TransactionReview {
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
            },
        },
        &mut effects,
    );
    still("review-recipient", &app);
    app.update(Message::Next, &mut effects);
    still("review-change", &app);
    app.update(Message::Next, &mut effects);
    still("review-confirm", &app);
    app.update(Message::Select, &mut effects);
    assert!(!app.screen().success_mark);
    app.update(Message::PsbtSigned { request_id: 2 }, &mut effects);
    assert!(app.screen().success_mark);
    check("signed-start", &app, 0);
    check("signed-mid", &app, 200);
    check("signed", &app, oled::SUCCESS_DURATION_MS);
    app.update(Message::Next, &mut effects);
    assert_eq!(app.screen().title, "Testnet");
    assert!(!app.screen().success_mark);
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
    for_each_screen(|name, app, elapsed_ms| {
        let filename = format!("{name}.pbm");
        let path = references.join(&filename);
        let actual = bitmap(app, elapsed_ms);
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
