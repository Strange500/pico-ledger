use core::sync::atomic::Ordering;
use embassy_futures::select::{select, Either};
use embassy_rp::i2c::I2c;
use embassy_rp::peripherals::I2C0;
use embassy_time::{Duration, Instant, Timer};
use ssd1306::{prelude::*, I2CDisplayInterface, Ssd1306};

use crate::signals::{DISPLAY_FRAME, DISPLAY_READY, MESSAGE_QUEUE};
use pico_ledger_core::signals::{Message, PhysicalButton};
use pico_ledger_core::ui::oled;
use pico_ledger_core::ui::state::AppModel;

const ANIMATION_FRAME_MS: u64 = 40;

#[derive(Default)]
struct SuccessAnimation {
    started: Option<Instant>,
}

impl SuccessAnimation {
    fn elapsed_ms(&mut self, visible: bool, now: Instant) -> u64 {
        if visible {
            (now - *self.started.get_or_insert(now)).as_millis()
        } else {
            self.started = None;
            oled::SUCCESS_DURATION_MS
        }
    }

    fn next_frame(&self, elapsed_ms: u64) -> Option<Instant> {
        let start = self
            .started
            .filter(|_| elapsed_ms < oled::SUCCESS_DURATION_MS)?;
        let next_ms = (elapsed_ms / ANIMATION_FRAME_MS + 1) * ANIMATION_FRAME_MS;
        Some(start + Duration::from_millis(next_ms.min(oled::SUCCESS_DURATION_MS)))
    }
}

fn report_frame(rendered: bool, redraw: bool) {
    if rendered {
        // Animation frames keep the same controls and must not discard a
        // button press captured while the checkmark was being drawn.
        if redraw || !DISPLAY_READY.load(Ordering::Acquire) {
            DISPLAY_FRAME
                .try_update(Ordering::AcqRel, Ordering::Acquire, |frame| {
                    Some(frame.saturating_add(1))
                })
                .ok();
        }
        DISPLAY_READY.store(true, Ordering::Release);
    } else {
        DISPLAY_READY.store(false, Ordering::Release);
        log_warn!("Failed to flush display buffer");
    }
}

/// Background task: drive the SSD1306 128x64 OLED over I2C (GP4 SDA, GP5 SCL).
#[embassy_executor::task]
pub async fn display_task(i2c: I2c<'static, I2C0, embassy_rp::i2c::Async>, initial: AppModel) {
    let interface = I2CDisplayInterface::new(i2c);
    let mut display = Ssd1306::new(interface, DisplaySize128x64, DisplayRotation::Rotate0)
        .into_buffered_graphics_mode();
    let mut app = initial;

    // Retry init a few times — the display may not be ready immediately after power-on.
    let mut initialized = false;
    for _ in 0..5 {
        if display.init().is_ok() {
            initialized = true;
            break;
        }
        log_info!("SSD1306 init failed, retrying in 500 ms...");
        Timer::after(Duration::from_millis(500)).await;
    }

    if !initialized {
        log_info!("SSD1306 not detected — check SDA=GP4, SCL=GP5, VCC=3V3, GND");
        return;
    }
    log_info!("SSD1306 initialized successfully.");

    let mut redraw = true;
    let mut deadline: Option<Instant> = None;
    let mut animation = SuccessAnimation::default();
    let mut animation_at = None;
    let mut animation_tick = false;
    loop {
        if redraw || animation_tick {
            let screen = app.screen();
            let elapsed_ms = animation.elapsed_ms(screen.success_mark, Instant::now());
            animation_at = animation.next_frame(elapsed_ms);
            let rendered =
                oled::draw_at(&mut display, &screen, elapsed_ms).is_ok() && display.flush().is_ok();
            report_frame(rendered, redraw);
            redraw = false;
            animation_tick = false;
        }
        let wake_at = match (deadline, animation_at) {
            (Some(lock), Some(frame)) => Some(lock.min(frame)),
            _ => deadline.or(animation_at),
        };
        let event = match wake_at {
            Some(at) if Instant::now() >= at => None,
            Some(at) => match select(Timer::at(at), MESSAGE_QUEUE.receive()).await {
                Either::First(()) => None,
                Either::Second(message) => Some(message),
            },
            None => Some(MESSAGE_QUEUE.receive().await),
        };
        // A newly polled timer can yield even after expiry. Recheck the deadline
        // before any event can extend it or approve an outstanding request.
        if deadline.is_some_and(|at| Instant::now() >= at) {
            app.update(Message::Lock, &mut FirmwareEffects);
            redraw = true;
            if app.inactivity_timeout().is_none() {
                deadline = None;
            } else {
                // Keep the expired deadline while the signer queue is full. Free
                // space for signer notifications without applying them to the UI.
                // The signer's lock command cancels any outstanding request.
                select(Timer::after_millis(10), MESSAGE_QUEUE.receive()).await;
            }
            continue;
        }
        let Some(event) = event else {
            animation_tick = true;
            continue;
        };
        let reset = matches!(event, Message::PhysicalButton { .. });
        let timeout_before = app.inactivity_timeout();
        let msg = match event {
            Message::PhysicalButton { button, frame } => {
                let current = DISPLAY_FRAME.load(Ordering::Acquire);
                if !DISPLAY_READY.load(Ordering::Acquire)
                    || current == 0
                    || current == u32::MAX
                    || frame != current
                {
                    continue;
                }
                match button {
                    PhysicalButton::Left => Message::Back,
                    PhysicalButton::Right => Message::Next,
                    PhysicalButton::Both => Message::Select,
                }
            }
            message => message,
        };
        app.update(msg, &mut FirmwareEffects);
        redraw = true;
        let timeout = app.inactivity_timeout();
        if reset || timeout != timeout_before {
            deadline =
                timeout.map(|duration| Instant::now() + Duration::from_secs(duration.as_secs()));
        }
    }
}

struct FirmwareEffects;
impl pico_ledger_core::signals::Effects for FirmwareEffects {
    fn send(
        &mut self,
        command: crate::signals::SignerMessage,
    ) -> Result<(), pico_ledger_core::signals::CommandQueueFull> {
        crate::signals::SIGNER_CHANNEL
            .try_send(command)
            .map_err(|_| pico_ledger_core::signals::CommandQueueFull)
    }
}
