//! Pixel layout for the 128 × 64 SSD1306. A different display can consume
//! the same `Screen` with its own renderer.

use embedded_graphics::{
    draw_target::DrawTarget,
    geometry::Point,
    mono_font::{
        ascii::{FONT_10X20, FONT_5X8, FONT_6X10},
        MonoFont, MonoTextStyle,
    },
    pixelcolor::{BinaryColor, Rgb565, RgbColor},
    text::{Alignment, Baseline, Text, TextStyleBuilder},
};
use embedded_gui::{
    adapter::DrawTargetColorExt,
    geometry::Rect,
    render::{RenderCtx, StrokeStyle},
};

use super::screen::Screen;

const WIDTH: u32 = 128;
const HEIGHT: u32 = 64;
const HEADER_HEIGHT: u32 = 12;
const CONTROLS_TOP: i32 = 52;
const BODY_HEIGHT: u32 = 40;
const SIDE_MARGIN: i32 = 4;
const TEXT_WIDTH: u32 = 120;
const TITLE_LEFT: i32 = 46;
pub const SUCCESS_DURATION_MS: u64 = 400;

/// Draw a complete frame into the supplied buffer. The driver owns flushing it.
pub fn draw<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &Screen,
) -> Result<(), D::Error> {
    draw_at(target, screen, SUCCESS_DURATION_MS)
}

/// Render a frame at the given time since the success screen opened.
pub fn draw_at<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &Screen,
    elapsed_ms: u64,
) -> Result<(), D::Error> {
    target.clear(BinaryColor::Off)?;
    let mut target = target.color_converted::<Rgb565>();
    let mut ctx = RenderCtx::new(&mut target, Rect::new(0, 0, WIDTH, HEIGHT));
    ctx.fill_rect(Rect::new(0, 0, WIDTH, HEADER_HEIGHT), Rgb565::WHITE)?;
    ctx.fill_rect(Rect::new(0, CONTROLS_TOP, WIDTH, 1), Rgb565::WHITE)?;
    let brand = if cfg!(feature = "test-mode") {
        "TEST /"
    } else {
        "PICO /"
    };
    draw_label(
        &mut ctx,
        Rect::new(SIDE_MARGIN, 0, 42, HEADER_HEIGHT),
        brand,
        Rgb565::BLACK,
        Alignment::Left,
        false,
    )?;
    draw_label(
        &mut ctx,
        Rect::new(TITLE_LEFT, 0, 78, HEADER_HEIGHT),
        &screen.title,
        Rgb565::BLACK,
        Alignment::Left,
        false,
    )?;

    let (body_top, available_height) = if screen.success_mark {
        draw_checkmark(&mut ctx, elapsed_ms)?;
        (38, 14)
    } else {
        (HEADER_HEIGHT, BODY_HEIGHT)
    };
    let rows = screen
        .lines
        .iter()
        .flatten()
        .take((available_height / 10) as usize);
    let allow_prominent = rows
        .clone()
        .map(|line| line_height(line.prominent))
        .sum::<u32>()
        <= available_height;
    let body_height: u32 = rows
        .clone()
        .map(|line| line_height(line.prominent && allow_prominent))
        .sum();
    let mut top = body_top + (available_height - body_height) / 2;
    let align = if screen.left_aligned {
        Alignment::Left
    } else {
        Alignment::Center
    };
    for line in rows {
        let prominent = line.prominent && allow_prominent;
        let height = line_height(prominent);
        draw_label(
            &mut ctx,
            Rect::new(SIDE_MARGIN, top as i32, TEXT_WIDTH, height),
            &line.text,
            Rgb565::WHITE,
            align,
            prominent,
        )?;
        top += height;
    }

    draw_label(
        &mut ctx,
        Rect::new(SIDE_MARGIN, CONTROLS_TOP + 1, TEXT_WIDTH, 11),
        &screen.controls,
        Rgb565::WHITE,
        Alignment::Center,
        false,
    )
}

fn draw_checkmark<D: DrawTarget<Color = Rgb565>>(
    ctx: &mut RenderCtx<'_, D>,
    elapsed_ms: u64,
) -> Result<(), D::Error> {
    const FIRST_STROKE_MS: u64 = 140;
    let start = Point::new(52, 26);
    let corner = Point::new(60, 34);
    let end = Point::new(75, 17);
    let style = StrokeStyle::new(Rgb565::WHITE).with_width(2);
    ctx.set_clip(Rect::new(0, HEADER_HEIGHT as i32, WIDTH, 26));

    if elapsed_ms != 0 {
        let tip = stroke_tip(start, corner, elapsed_ms, FIRST_STROKE_MS);
        ctx.draw_line_styled(start.x, start.y, tip.x, tip.y, style)?;
    }
    if elapsed_ms > FIRST_STROKE_MS {
        let tip = stroke_tip(
            corner,
            end,
            elapsed_ms - FIRST_STROKE_MS,
            SUCCESS_DURATION_MS - FIRST_STROKE_MS,
        );
        ctx.draw_line_styled(corner.x, corner.y, tip.x, tip.y, style)?;
    }
    Ok(())
}

fn stroke_tip(start: Point, end: Point, elapsed_ms: u64, duration_ms: u64) -> Point {
    start + (end - start) * elapsed_ms.min(duration_ms) as i32 / duration_ms as i32
}

fn draw_label<D: DrawTarget<Color = Rgb565>>(
    ctx: &mut RenderCtx<'_, D>,
    bounds: Rect,
    text: &str,
    color: Rgb565,
    align: Alignment,
    prominent: bool,
) -> Result<(), D::Error> {
    let font = fitting_font(text, bounds.w, prominent);
    let x = bounds.x
        + match align {
            Alignment::Left => 0,
            Alignment::Center => bounds.w as i32 / 2,
            Alignment::Right => bounds.w as i32 - 1,
        };
    let y = bounds.y + (bounds.h.saturating_sub(font.character_size.height) / 2) as i32;
    // The mono font adapter in embedded-gui 0.2.7 positions glyphs at a baseline.
    // Draw with an explicit top baseline and clipping for this label.
    let style = TextStyleBuilder::new()
        .alignment(align)
        .baseline(Baseline::Top)
        .build();
    let label = Text::with_text_style(
        text,
        Point::new(x, y),
        MonoTextStyle::new(font, color),
        style,
    );
    ctx.set_clip(bounds);
    ctx.draw_embedded_graphics(&label).map(|_| ())
}

fn line_height(prominent: bool) -> u32 {
    if prominent {
        20
    } else {
        10
    }
}

fn fitting_font(text: &str, width: u32, prominent: bool) -> &'static MonoFont<'static> {
    let chars = text.chars().count();
    if prominent && chars <= (width / 10) as usize {
        &FONT_10X20
    } else if chars <= (width / 6) as usize {
        &FONT_6X10
    } else {
        &FONT_5X8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{
        screen::Line,
        screens::{init_screen::InitScreen, pin_screen::PinScreen},
        state::AppModel,
    };
    use embedded_graphics::{
        framebuffer::Framebuffer,
        geometry::Point,
        image::GetPixel,
        pixelcolor::raw::{LittleEndian, RawU1},
    };

    type Frame = Framebuffer<BinaryColor, RawU1, LittleEndian, 128, 64, 1024>;

    #[test]
    fn body_text_stays_inside_its_row() {
        let render = |text| {
            let screen = Screen::new(
                "Testnet",
                [
                    Line::text(""),
                    Line::text(text),
                    Line::text(""),
                    Line::text(""),
                ],
                "",
            );
            let mut frame = Frame::new();
            draw(&mut frame, &screen).unwrap();
            frame
        };
        let empty = render("");
        let actual = render("Amount 90000 sat");
        assert_ne!(actual, empty);
        for y in 0..64 {
            for x in 0..128 {
                if actual.pixel(Point::new(x, y)) != empty.pixel(Point::new(x, y)) {
                    assert!(
                        (22..32).contains(&y),
                        "row pixel outside its bounds at ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn receive_keeps_the_last_character_of_a_full_width_address_row() {
        let render = |last_row| {
            let screen = Screen::new(
                "Receive",
                [
                    Line::text("Testnet #0"),
                    Line::text("tb1q0123456789abcdef"),
                    Line::text(last_row),
                    Line::text("xy"),
                ],
                "L/R:Index Both:Done",
            )
            .left_aligned();
            let mut frame = Frame::new();
            draw(&mut frame, &screen).unwrap();
            frame
        };
        let first = render("0123456789012345678a");
        let second = render("0123456789012345678z");
        assert!((32..42).any(|y| (118..124)
            .any(|x| { first.pixel(Point::new(x, y)) != second.pixel(Point::new(x, y)) })));
    }

    #[test]
    fn switching_screens_clears_the_previous_oled_frame() {
        let welcome = AppModel::Init(InitScreen::new()).screen();
        let lock = AppModel::Lock(PinScreen::new()).screen();
        let mut frame = Frame::new();
        draw(&mut frame, &welcome).unwrap();
        assert_eq!(frame.pixel(Point::new(0, 0)), Some(BinaryColor::On));
        assert!(frame.data().iter().any(|byte| *byte != 0));
        let welcome_frame = frame.clone();
        draw(&mut frame, &lock).unwrap();

        let mut fresh = Frame::new();
        draw(&mut fresh, &lock).unwrap();
        assert_ne!(frame, welcome_frame);
        assert_eq!(frame, fresh);
    }
}
