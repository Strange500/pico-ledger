use core::sync::atomic::Ordering;

use crate::signals::{Message, DISPLAY_FRAME, DISPLAY_READY, MESSAGE_QUEUE, SIGN_HOLD_FRAME};
use embassy_futures::select::{select, Either};
use embassy_rp::gpio::Input;
use embassy_time::{Duration, Instant, Timer};
use pico_ledger_core::signals::PhysicalButton;
use pico_ledger_core::ui::screen::SIGN_HOLD_MS;

async fn hold_to_sign(left: &mut Input<'static>, right: &mut Input<'static>, frame: u32) {
    let start = Instant::now();
    if MESSAGE_QUEUE
        .try_send(Message::PhysicalHoldStarted {
            frame,
            started_ms: start.as_millis(),
        })
        .is_err()
    {
        return;
    }

    let released = select(left.wait_for_high(), right.wait_for_high());
    let completed = matches!(
        select(
            released,
            Timer::at(start + Duration::from_millis(SIGN_HOLD_MS))
        )
        .await,
        Either::Second(())
    ) && left.is_low()
        && right.is_low();
    MESSAGE_QUEUE
        .send(Message::PhysicalHoldEnded { frame, completed })
        .await;
}

#[embassy_executor::task]
pub async fn dual_button_task(mut btn_left: Input<'static>, mut btn_right: Input<'static>) {
    loop {
        // 1. Sleep the CPU until EITHER button generates a falling edge
        match select(
            btn_left.wait_for_falling_edge(),
            btn_right.wait_for_falling_edge(),
        )
        .await
        {
            Either::First(()) | Either::Second(()) => {
                let frame = DISPLAY_FRAME.load(Ordering::Acquire);
                let ready = DISPLAY_READY.load(Ordering::Acquire);
                // 2. The Grace Period
                // Wait 50ms to debounce the mechanical switch and give the
                // user's other finger time to complete the simultaneous press.
                Timer::after_millis(50).await;

                // 3. Read the actual physical state of both pins
                let left_pressed = btn_left.is_low();
                let right_pressed = btn_right.is_low();

                // 4. Evaluate the combined state and send exactly one Message
                let button = if left_pressed && right_pressed {
                    Some(PhysicalButton::Both)
                } else if left_pressed {
                    Some(PhysicalButton::Left)
                } else if right_pressed {
                    Some(PhysicalButton::Right)
                } else {
                    None
                };
                if let Some(button) = button.filter(|_| ready) {
                    if button == PhysicalButton::Both
                        && frame != 0
                        && frame == SIGN_HOLD_FRAME.load(Ordering::Acquire)
                    {
                        hold_to_sign(&mut btn_left, &mut btn_right, frame).await;
                    } else {
                        MESSAGE_QUEUE
                            .send(Message::PhysicalButton { button, frame })
                            .await;
                    }
                }

                // 5. Wait for the user to physically release both buttons
                // This prevents rapid-fire events if they hold the buttons down.
                while btn_left.is_low() || btn_right.is_low() {
                    Timer::after_millis(10).await;
                }

                // Debounce the release
                Timer::after_millis(50).await;
            }
        }
    }
}
