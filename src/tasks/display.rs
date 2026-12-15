use buoyant::render_target::RenderTarget;
use buoyant::{
    app::App, primitives::Size, render_target::EmbeddedGraphicsRenderTarget, view::prelude::*,
};
use core::sync::atomic::Ordering;
use embassy_futures::select::{select, Either};
use embassy_rp::i2c::I2c;
use embassy_rp::peripherals::I2C0;
use embassy_time::{Duration, Instant, Timer};
use embedded_graphics::{pixelcolor::BinaryColor, prelude::*};
use ssd1306::{prelude::*, I2CDisplayInterface, Ssd1306};

use crate::signals::{DISPLAY_FRAME, DISPLAY_READY, MESSAGE_QUEUE};
use pico_ledger_core::signals::{Message, PhysicalButton};
use pico_ledger_core::ui::screens::init_screen::InitScreen;
use pico_ledger_core::ui::state::AppModel;

/// Background task: drive the SSD1306 128x64 OLED over I2C (GP4 SDA, GP5 SCL).
#[embassy_executor::task]
pub async fn display_task(i2c: I2c<'static, I2C0, embassy_rp::i2c::Async>) {
    let interface = I2CDisplayInterface::new(i2c);
    let mut display = Ssd1306::new(interface, DisplaySize128x64, DisplayRotation::Rotate0)
        .into_buffered_graphics_mode();
    let size = Size::new(display.size().width, display.size().height);
    let mut app = App::new(AppModel::Init(InitScreen::new()), size, view);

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

    let mut target = EmbeddedGraphicsRenderTarget::new(&mut display);

    let mut deadline = None;
    loop {
        if app.should_redraw() || target.clear_animation_status() {
            target.clear(BinaryColor::Off);
            // Render animated transition between source and target trees
            app.render_animated(&mut target, &BinaryColor::On);
            // Clear for the next frame
            if let Ok(()) = target.display_mut().flush() {
                DISPLAY_FRAME
                    .try_update(Ordering::AcqRel, Ordering::Acquire, |frame| {
                        Some(frame.saturating_add(1))
                    })
                    .ok();
                DISPLAY_READY.store(true, Ordering::Release);
            } else {
                DISPLAY_READY.store(false, Ordering::Release);
                log_warn!("Failed to flush display buffer");
            }
        }
        let event = match deadline {
            Some(at) if Instant::now() >= at => None,
            Some(at) => match select(Timer::at(at), MESSAGE_QUEUE.receive()).await {
                Either::First(()) => None,
                Either::Second(message) => Some(message),
            },
            None => Some(MESSAGE_QUEUE.receive().await),
        };
        // A newly polled timer can yield even after expiry. Recheck the deadline
        // before any event can extend it or approve an outstanding request.
        let Some(event) = event.filter(|_| deadline.is_none_or(|at| Instant::now() < at)) else {
            app.state_mut().update(Message::Lock, &mut FirmwareEffects);
            if app.state().inactivity_timeout().is_none() {
                deadline = None;
            } else {
                // Keep the expired deadline while the signer queue is full. Free
                // space for signer notifications without applying them to the UI.
                // The signer's lock command cancels any outstanding request.
                select(Timer::after_millis(10), MESSAGE_QUEUE.receive()).await;
            }
            continue;
        };
        let reset = matches!(event, Message::PhysicalButton { .. });
        let timeout_before = app.state().inactivity_timeout();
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
        app.state_mut().update(msg, &mut FirmwareEffects);
        let timeout = app.state().inactivity_timeout();
        if reset || timeout != timeout_before {
            deadline =
                timeout.map(|duration| Instant::now() + Duration::from_secs(duration.as_secs()));
        }
    }
}

pub(crate) fn view(state: &AppModel) -> impl View<BinaryColor, AppModel> + use<> {
    state.view()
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
