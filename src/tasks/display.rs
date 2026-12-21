use core::sync::atomic::Ordering;
use embassy_futures::select::{select, Either};
use embassy_rp::i2c::I2c;
use embassy_rp::peripherals::I2C0;
use embassy_time::{Duration, Instant, Timer};
use ssd1306::{prelude::*, I2CDisplayInterface, Ssd1306};

use crate::signals::{DISPLAY_FRAME, DISPLAY_READY, MESSAGE_QUEUE, SIGN_HOLD_FRAME};
use pico_ledger_core::signals::{Message, PhysicalButton};
use pico_ledger_core::ui::oled::{self, Animation, OledFrame};
use pico_ledger_core::ui::screen::{Activity, Screen};
use pico_ledger_core::ui::state::AppModel;

const ANIMATION_FRAME_MS: u64 = 32;
const RECEIVE_WAIT_MS: u64 = 120;

struct Playing {
    animation: Animation,
    start: Instant,
    previous: Option<Screen>,
}

impl Playing {
    fn frame(&self, now: Instant) -> (Animation, u64) {
        (self.animation, (now - self.start).as_millis())
    }

    fn next_frame(&self, elapsed_ms: u64) -> Option<Instant> {
        let duration = self.animation.duration_ms();
        if elapsed_ms >= duration {
            return None;
        }
        let next_ms = (elapsed_ms / ANIMATION_FRAME_MS + 1) * ANIMATION_FRAME_MS;
        Some(self.start + Duration::from_millis(next_ms.min(duration)))
    }
}

struct ReceiveWait {
    screen: Screen,
    button: Option<PhysicalButton>,
    show_at: Instant,
}

struct Presentation {
    screen: Screen,
    playing: Option<Playing>,
    receive_wait: Option<ReceiveWait>,
}

impl Presentation {
    fn play(&mut self, animation: Animation, start: Instant) {
        self.playing = Some(Playing {
            animation,
            start,
            previous: None,
        });
    }

    fn update(&mut self, screen: Screen, button: Option<PhysicalButton>) -> bool {
        let waiting = self.receive_wait.take();
        if screen.activity == Activity::Receiving {
            if let Some(wait) = waiting {
                self.receive_wait = Some(wait);
                return false;
            }
            if self.screen == screen {
                return false;
            }
            self.receive_wait = Some(ReceiveWait {
                screen,
                button,
                show_at: Instant::now() + Duration::from_millis(RECEIVE_WAIT_MS),
            });
            self.playing = None;
            DISPLAY_READY.store(false, Ordering::Release);
            return true;
        }

        if screen == self.screen {
            return waiting.is_some();
        }
        let button = waiting
            .filter(|wait| screen.paged && screen.title == wait.screen.title)
            .and_then(|wait| wait.button)
            .or(button);
        let animation = select_animation(&self.screen, &screen, button);
        let previous = core::mem::replace(&mut self.screen, screen);
        self.playing = animation.map(|animation| Playing {
            animation,
            start: Instant::now(),
            previous: animation.changes_screen().then_some(previous),
        });
        DISPLAY_READY.store(false, Ordering::Release);
        true
    }

    fn show_receive_wait(&mut self, now: Instant) {
        if self
            .receive_wait
            .as_ref()
            .is_some_and(|wait| now >= wait.show_at)
        {
            if let Some(wait) = self.receive_wait.take() {
                self.screen = wait.screen;
            }
        }
    }

    fn paint(&self, frame: &mut OledFrame, now: Instant) -> (Option<Instant>, bool) {
        let mut next = self.receive_wait.as_ref().map(|wait| wait.show_at);
        let mut moving = next.is_some();
        if let Some(playing) = &self.playing {
            let (animation, elapsed) = playing.frame(now);
            next = playing.next_frame(elapsed);
            if let Some(previous) = &playing.previous {
                oled::draw_transition(frame, previous, &self.screen, animation, elapsed).unwrap();
                moving = next.is_some();
            } else {
                oled::draw_at(frame, &self.screen, Some((animation, elapsed))).unwrap();
            }
        } else {
            oled::draw(frame, &self.screen).unwrap();
        }
        (next, moving)
    }

    fn stop_hold(&mut self) -> bool {
        if self
            .playing
            .as_ref()
            .is_some_and(|p| p.animation == Animation::Hold)
        {
            self.playing = None;
            true
        } else {
            false
        }
    }

    fn report_frame(&self, rendered: bool, moving: bool) {
        if !rendered {
            DISPLAY_READY.store(false, Ordering::Release);
            log_warn!("Failed to flush display buffer");
        } else if !moving && !DISPLAY_READY.load(Ordering::Acquire) {
            let next = DISPLAY_FRAME.load(Ordering::Relaxed).saturating_add(1);
            SIGN_HOLD_FRAME.store(
                if self.screen.hold_to_sign { next } else { 0 },
                Ordering::Relaxed,
            );
            DISPLAY_FRAME.store(next, Ordering::Release);
            DISPLAY_READY.store(true, Ordering::Release);
        }
    }
}

fn select_animation(
    previous: &Screen,
    next: &Screen,
    button: Option<PhysicalButton>,
) -> Option<Animation> {
    if next.success_mark {
        return Some(Animation::Success);
    }
    if previous.activity != Activity::Idle
        || next.activity != Activity::Idle
        || previous.success_mark
    {
        return None;
    }
    match button {
        Some(PhysicalButton::Left) if previous.paged && next.paged => Some(Animation::SlideRight),
        Some(PhysicalButton::Right) if previous.paged && next.paged => Some(Animation::SlideLeft),
        Some(_) if previous.title != next.title => Some(Animation::SlideUp),
        _ => None,
    }
}

fn current_frame(frame: u32) -> bool {
    DISPLAY_READY.load(Ordering::Acquire)
        && frame != 0
        && frame != u32::MAX
        && DISPLAY_FRAME.load(Ordering::Acquire) == frame
}

async fn wait_for_event(wake_at: Option<Instant>) -> Option<Message> {
    match wake_at {
        Some(at) => match select(MESSAGE_QUEUE.receive(), Timer::at(at)).await {
            Either::First(message) => Some(message),
            Either::Second(()) => None,
        },
        None => Some(MESSAGE_QUEUE.receive().await),
    }
}

type FlushObserver = fn(&OledFrame);

/// Background task: drive the SSD1306 128x64 OLED over I2C (GP4 SDA, GP5 SCL).
#[embassy_executor::task]
pub async fn display_task(
    i2c: I2c<'static, I2C0, embassy_rp::i2c::Async>,
    initial: AppModel,
    observe_flush: Option<FlushObserver>,
) {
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

    let mut presentation = Presentation {
        screen: app.screen(),
        playing: None,
        receive_wait: None,
    };
    let mut last_frame = OledFrame::new();
    let mut next_frame = OledFrame::new();
    let mut redraw = true;
    let mut deadline = inactivity_deadline(&app);
    let mut animation_at = None;
    loop {
        if redraw {
            let now = Instant::now();
            presentation.show_receive_wait(now);
            let (next, moving) = presentation.paint(&mut next_frame, now);
            animation_at = next;
            let rendered = oled::copy_changed(&mut display, &last_frame, &next_frame).is_ok()
                && display.flush().is_ok();
            if rendered {
                core::mem::swap(&mut last_frame, &mut next_frame);
            } else {
                // A failed flush may have sent part of a frame. Reset the
                // driver buffer so the next attempt sends a full image.
                display.clear_buffer();
                last_frame.data_mut().fill(0);
                presentation.stop_hold();
                animation_at = Some(now + Duration::from_millis(ANIMATION_FRAME_MS));
            }
            presentation.report_frame(rendered, moving);
            if let Some(observe) = observe_flush.filter(|_| rendered) {
                observe(&last_frame);
            }
            if next.is_none()
                && presentation
                    .playing
                    .as_ref()
                    .is_some_and(|p| p.animation != Animation::Hold)
            {
                presentation.playing = None;
            }
        }
        let wake_at = match (deadline, animation_at) {
            (Some(lock), Some(frame)) => Some(lock.min(frame)),
            _ => deadline.or(animation_at),
        };
        let event = wait_for_event(wake_at).await;
        // A newly polled timer can yield even after expiry. Recheck the deadline
        // before any event can extend it or approve an outstanding request.
        if deadline.is_some_and(|at| Instant::now() >= at) {
            app.update(Message::Lock, &mut FirmwareEffects);
            let cancelled_hold = presentation.stop_hold();
            redraw = presentation.update(app.screen(), None) || cancelled_hold;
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
            redraw = true;
            continue;
        };
        let hold_started = matches!(event, Message::PhysicalHoldStarted { .. });
        let timeout_before = app.inactivity_timeout();
        let (message, button, repaint) = input(event, &mut presentation);
        redraw = repaint;
        if let Some(message) = message {
            app.update(message, &mut FirmwareEffects);
            redraw |= presentation.update(app.screen(), button);
        }
        if button.is_some()
            || (hold_started && repaint)
            || app.inactivity_timeout() != timeout_before
        {
            deadline = inactivity_deadline(&app);
        }
    }
}

fn inactivity_deadline(app: &AppModel) -> Option<Instant> {
    app.inactivity_timeout()
        .map(|duration| Instant::now() + Duration::from_secs(duration.as_secs()))
}

fn input(
    event: Message,
    presentation: &mut Presentation,
) -> (Option<Message>, Option<PhysicalButton>, bool) {
    match event {
        Message::PhysicalHoldStarted { frame, started_ms }
            if current_frame(frame) && presentation.screen.hold_to_sign =>
        {
            presentation.play(Animation::Hold, Instant::from_millis(started_ms));
            (None, None, true)
        }
        Message::PhysicalHoldEnded { frame, completed } if current_frame(frame) => {
            let was_holding = presentation.stop_hold();
            let select = completed && was_holding && presentation.screen.hold_to_sign;
            (
                select.then_some(Message::ConfirmSignHold),
                select.then_some(PhysicalButton::Both),
                was_holding,
            )
        }
        Message::PhysicalButton { button, frame } if current_frame(frame) => {
            let message = match button {
                PhysicalButton::Left => Message::Back,
                PhysicalButton::Right => Message::Next,
                PhysicalButton::Both => Message::Select,
            };
            (Some(message), Some(button), false)
        }
        Message::PhysicalButton { .. }
        | Message::PhysicalHoldStarted { .. }
        | Message::PhysicalHoldEnded { .. } => (None, None, false),
        message => (Some(message), None, false),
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
