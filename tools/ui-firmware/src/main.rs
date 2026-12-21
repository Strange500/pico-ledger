//! OLED test application. No wallet storage, normal USB protocol or signer task.

#![no_std]
#![no_main]

extern crate alloc;

use bitcoin::{hashes::Hash, Txid};
use core::{cell::RefCell, sync::atomic::Ordering};
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::{
    bind_interrupts,
    i2c::{Config as I2cConfig, I2c, InterruptHandler as I2cInterrupt},
    peripherals::{I2C0, USB},
    usb::{Driver, InterruptHandler as UsbInterrupt},
};
use embassy_sync::{
    blocking_mutex::{raw::CriticalSectionRawMutex, Mutex},
    channel::Channel,
};
use embassy_time::{with_timeout, Duration, Instant, Timer};
use embassy_usb::{
    class::cdc_acm::{CdcAcmClass, State},
    driver::Driver as UsbDriver,
    Builder, Config,
};
use embedded_alloc::LlffHeap;
use panic_probe as _;
use pico_ledger_core::{
    psbt::{ReviewedOutput, TransactionReview},
    signals::{Message, PhysicalButton, SignerMessage},
    ui::{
        oled::OledFrame, screen::SIGN_HOLD_MS, screens::home_screen::HomeScreen, state::AppModel,
    },
};

#[macro_use]
#[path = "../../../src/macros.rs"]
mod macros;
#[path = "../../../src/tasks/display.rs"]
mod display;
mod signals;
use signals::{DISPLAY_FRAME, DISPLAY_READY, MESSAGE_QUEUE, SIGNER_CHANNEL, SIGN_HOLD_FRAME};

const USB_PACKET: usize = 64;
const DISPLAY_BYTES: usize = 1024;
const SNAPSHOT_HEADER: usize = 17;
const RECEIVE: &str = "tb1qmkeqzr4mxnhpzayzwgxllg6jjs5w5ej0kyhwnp";
const RECIPIENT: &str = "tb1qwnf2mr9y246q5ttkjyy5y302era3frexsn7s26";

#[global_allocator]
static HEAP: LlffHeap = LlffHeap::empty();

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => UsbInterrupt<USB>;
    I2C0_IRQ => I2cInterrupt<I2C0>;
});

struct Snapshot {
    count: u32,
    time_ms: u64,
    pixels: [u8; DISPLAY_BYTES],
}
static LAST: Mutex<CriticalSectionRawMutex, RefCell<Snapshot>> =
    Mutex::new(RefCell::new(Snapshot {
        count: 0,
        time_ms: 0,
        pixels: [0; DISPLAY_BYTES],
    }));

fn observe(frame: &OledFrame) {
    LAST.lock(|slot| {
        let mut last = slot.borrow_mut();
        last.count = last.count.saturating_add(1);
        last.time_ms = Instant::now().as_millis();
        last.pixels.copy_from_slice(frame.data());
    });
}

#[derive(Clone, Copy)]
enum Input {
    OpenReview,
    Back,
    Next,
    Done,
    ShortHold,
    LongHold,
}

impl Input {
    fn parse(command: u8) -> Option<Self> {
        Some(match command {
            b'T' => Self::OpenReview,
            b'L' => Self::Back,
            b'R' => Self::Next,
            b'B' => Self::Done,
            b'H' => Self::ShortHold,
            b'Y' => Self::LongHold,
            _ => return None,
        })
    }
}

static INPUT: Channel<CriticalSectionRawMutex, Input, 1> = Channel::new();

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    // All dynamic data belongs to the synthetic UI model and its fixtures.
    unsafe {
        embedded_alloc::init!(HEAP, 24 * 1024);
    }
    let p = embassy_rp::init(Default::default());
    let mut i2c_config = I2cConfig::default();
    i2c_config.frequency = 400_000;
    let i2c = I2c::new_async(p.I2C0, p.PIN_5, p.PIN_4, Irqs, i2c_config);
    spawner.spawn(
        display::display_task(i2c, AppModel::Home(HomeScreen::new()), Some(observe)).unwrap(),
    );
    spawner.spawn(input_task().unwrap());
    spawner.spawn(fixtures().unwrap());
    run_usb(Driver::new(p.USB, Irqs)).await;
}

async fn run_usb(driver: Driver<'static, USB>) {
    let mut state = State::new();
    let mut config_bytes = [0; 128];
    let mut bos = [0; 32];
    let mut control = [0; USB_PACKET];
    let mut config = Config::new(0xc0de, 0xcb01);
    config.product = Some("Pico Ledger OLED test");
    config.serial_number = Some("PICOLEDGER-UI-1");
    let mut builder = Builder::new(
        driver,
        config,
        &mut config_bytes,
        &mut bos,
        &mut [],
        &mut control,
    );
    let mut serial = CdcAcmClass::new(&mut builder, &mut state, USB_PACKET as u16);
    let mut device = builder.build();
    join(device.run(), serve(&mut serial)).await;
}

async fn serve<'d, D: UsbDriver<'d>>(serial: &mut CdcAcmClass<'d, D>) {
    let mut request = [0; USB_PACKET];
    let mut response = [0; SNAPSHOT_HEADER + DISPLAY_BYTES];
    loop {
        serial.wait_connection().await;
        while let Ok(size) = serial.read_packet(&mut request).await {
            let bytes: &[u8] = match (size, request[0]) {
                (1, b'P') => b"PUI1",
                (1, b'S') => {
                    response[..4].copy_from_slice(b"PUI1");
                    LAST.lock(|slot| {
                        let frame = slot.borrow();
                        response[4..8].copy_from_slice(&frame.count.to_le_bytes());
                        response[8..16].copy_from_slice(&frame.time_ms.to_le_bytes());
                        response[16] = u8::from(DISPLAY_READY.load(Ordering::Acquire));
                        response[SNAPSHOT_HEADER..].copy_from_slice(&frame.pixels);
                    });
                    &response[..]
                }
                (1, command)
                    if Input::parse(command).is_some_and(|input| INPUT.try_send(input).is_ok()) =>
                {
                    b"K"
                }
                _ => b"E",
            };
            for packet in bytes.chunks(USB_PACKET) {
                if !matches!(
                    with_timeout(Duration::from_secs(1), serial.write_packet(packet)).await,
                    Ok(Ok(()))
                ) {
                    break;
                }
            }
        }
    }
}

#[embassy_executor::task]
async fn input_task() {
    loop {
        let input = INPUT.receive().await;
        let frame = DISPLAY_FRAME.load(Ordering::Acquire);
        if !DISPLAY_READY.load(Ordering::Acquire) {
            continue;
        }
        let button = match input {
            Input::OpenReview => {
                MESSAGE_QUEUE.send(fixture_review()).await;
                continue;
            }
            Input::Back => PhysicalButton::Left,
            Input::Next => PhysicalButton::Right,
            Input::Done => PhysicalButton::Both,
            Input::ShortHold | Input::LongHold => {
                if SIGN_HOLD_FRAME.load(Ordering::Acquire) == frame {
                    let started = Instant::now();
                    MESSAGE_QUEUE
                        .send(Message::PhysicalHoldStarted {
                            frame,
                            started_ms: started.as_millis(),
                        })
                        .await;
                    let long = matches!(input, Input::LongHold);
                    Timer::at(
                        started + Duration::from_millis(if long { SIGN_HOLD_MS } else { 400 }),
                    )
                    .await;
                    MESSAGE_QUEUE
                        .send(Message::PhysicalHoldEnded {
                            frame,
                            completed: long,
                        })
                        .await;
                }
                continue;
            }
        };
        MESSAGE_QUEUE
            .send(Message::PhysicalButton { button, frame })
            .await;
    }
}

fn fixture_review() -> Message {
    Message::PsbtReview {
        request_id: 1,
        review: TransactionReview {
            txid: Txid::all_zeros(),
            version: 2,
            lock_time: 300_000,
            input_count: 1,
            sequences: alloc::vec![0xffff_fffd],
            total_input_sat: 100_000,
            total_output_sat: 99_000,
            fee_sat: 1_000,
            outputs: alloc::vec![
                ReviewedOutput {
                    address: RECIPIENT.into(),
                    amount_sat: 90_000,
                    is_change: false
                },
                ReviewedOutput {
                    address: RECEIVE.into(),
                    amount_sat: 9_000,
                    is_change: true
                },
            ],
        },
    }
}

#[embassy_executor::task]
async fn fixtures() {
    loop {
        let event = match SIGNER_CHANNEL.receive().await {
            SignerMessage::DeriveReceiveAddress { index } => Message::ReceiveAddress {
                index,
                result: Ok(RECEIVE.into()),
            },
            SignerMessage::ApprovePsbt { request_id: 1 } => {
                Timer::after_millis(150).await;
                Message::PsbtSigned { request_id: 1 }
            }
            _ => continue,
        };
        MESSAGE_QUEUE.send(event).await;
    }
}
