//! Pixel layout for the 128 × 64 SSD1306. A different display can consume
//! the same `Screen` with its own renderer.

use embedded_graphics::{
    draw_target::DrawTarget,
    framebuffer::Framebuffer,
    geometry::Point,
    mono_font::{
        ascii::{FONT_10X20, FONT_5X8, FONT_6X10, FONT_8X13},
        MonoFont, MonoTextStyle,
    },
    pixelcolor::{
        raw::{LittleEndian, RawU1},
        BinaryColor, Rgb565, RgbColor,
    },
    text::{Alignment, Baseline, Text, TextStyleBuilder},
    Pixel,
};
use embedded_gui::{
    adapter::DrawTargetColorExt,
    geometry::Rect,
    render::{RenderCtx, StrokeStyle},
};

use super::screen::{Activity, Screen, TextSize, SIGN_HOLD_MS};

const WIDTH: u32 = 128;
const HEIGHT: u32 = 64;
const HEADER_HEIGHT: u32 = 12;
const CONTROLS_TOP: i32 = 52;
const BODY_HEIGHT: u32 = 40;
const SIDE_MARGIN: i32 = 4;
const TEXT_WIDTH: u32 = 120;
const TITLE_LEFT: i32 = 46;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Animation {
    SlideLeft,
    SlideRight,
    SlideUp,
    Hold,
    Success,
}

impl Animation {
    pub fn duration_ms(self) -> u64 {
        match self {
            Self::SlideLeft | Self::SlideRight | Self::SlideUp => 224,
            Self::Hold => SIGN_HOLD_MS,
            Self::Success => 400,
        }
    }

    pub fn changes_screen(self) -> bool {
        matches!(self, Self::SlideLeft | Self::SlideRight | Self::SlideUp)
    }
}

pub type OledFrame = Framebuffer<BinaryColor, RawU1, LittleEndian, 128, 64, 1024>;

// Keep unchanged pixels out of the SSD1306 driver's dirty rectangle. In
// particular, the hold meter then only transfers the rows of the footer.
pub fn copy_changed<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    before: &OledFrame,
    after: &OledFrame,
) -> Result<(), D::Error> {
    let changes = before.data().iter().zip(after.data()).enumerate();
    target.draw_iter(changes.flat_map(|(index, (&old, &new))| {
        let mut changed = old ^ new;
        core::iter::from_fn(move || {
            if changed == 0 {
                return None;
            }
            let bit = changed.leading_zeros();
            let mask = 0x80 >> bit;
            changed &= !mask;
            let x = (index as u32 * 8) % WIDTH + bit;
            let y = (index as u32 * 8) / WIDTH;
            let color = if new & mask == 0 {
                BinaryColor::Off
            } else {
                BinaryColor::On
            };
            Some(Pixel(Point::new(x as i32, y as i32), color))
        })
    }))
}

/// Draw a complete frame into the supplied buffer. The driver owns flushing it.
pub fn draw<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &Screen,
) -> Result<(), D::Error> {
    draw_at(target, screen, None)
}

/// Render a frame at the given time into an animation.
pub fn draw_at<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &Screen,
    frame: Option<(Animation, u64)>,
) -> Result<(), D::Error> {
    draw_frame(target, screen, frame, None)
}

/// Draw the outgoing and incoming content in the same viewport.
pub fn draw_transition<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    previous: &Screen,
    screen: &Screen,
    animation: Animation,
    elapsed_ms: u64,
) -> Result<(), D::Error> {
    let extent = match animation {
        Animation::SlideLeft => Point::new(WIDTH as i32, 0),
        Animation::SlideRight => Point::new(-(WIDTH as i32), 0),
        Animation::SlideUp => Point::new(0, BODY_HEIGHT as i32),
        _ => return draw_at(target, screen, Some((animation, elapsed_ms))),
    };
    let duration = animation.duration_ms();
    if elapsed_ms >= duration {
        return draw(target, screen);
    }
    let elapsed = elapsed_ms as i32;
    let duration = duration as i32;
    // Blend linear and smoothstep progress so movement starts gently and
    // still advances at the first visible frame on a 128 × 64 panel.
    let smooth = elapsed * elapsed * (3 * duration - 2 * elapsed) / (duration * duration);
    let travelled = extent * (elapsed + smooth) / (2 * duration);
    draw_frame(target, screen, None, Some((previous, extent, travelled)))
}

fn draw_frame<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &Screen,
    frame: Option<(Animation, u64)>,
    transition: Option<(&Screen, Point, Point)>,
) -> Result<(), D::Error> {
    target.clear(BinaryColor::Off)?;
    let mut target = target.color_converted::<Rgb565>();
    let mut ctx = RenderCtx::new(&mut target, Rect::new(0, 0, WIDTH, HEIGHT));
    let chrome = transition.map_or(screen, |(previous, extent, travelled)| {
        if 2 * (travelled.x.abs() + travelled.y.abs()) < extent.x.abs() + extent.y.abs() {
            previous
        } else {
            screen
        }
    });
    ctx.fill_rect(Rect::new(0, 0, WIDTH, HEADER_HEIGHT), Rgb565::WHITE)?;
    ctx.fill_rect(Rect::new(0, CONTROLS_TOP, WIDTH, 1), Rgb565::WHITE)?;
    draw_header(&mut ctx, chrome)?;

    if let Some((previous, extent, travelled)) = transition {
        draw_body(&mut ctx, previous, None, -travelled)?;
        draw_body(&mut ctx, screen, None, extent - travelled)?;
    } else {
        draw_body(&mut ctx, screen, frame, Point::zero())?;
    }
    draw_controls(&mut ctx, chrome, frame)
}

fn draw_header<D: DrawTarget<Color = Rgb565>>(
    ctx: &mut RenderCtx<'_, D>,
    screen: &Screen,
) -> Result<(), D::Error> {
    let (left, width) = if screen.full_title {
        if cfg!(feature = "test-mode") {
            draw_label(
                ctx,
                Rect::new(107, 0, 20, HEADER_HEIGHT),
                "TEST",
                Rgb565::BLACK,
                Alignment::Left,
                TextSize::Normal,
            )?;
            (2, 105)
        } else {
            (SIDE_MARGIN, TEXT_WIDTH)
        }
    } else {
        let brand = if cfg!(feature = "test-mode") {
            "TEST /"
        } else {
            "PICO /"
        };
        draw_label(
            ctx,
            Rect::new(SIDE_MARGIN, 0, 42, HEADER_HEIGHT),
            brand,
            Rgb565::BLACK,
            Alignment::Left,
            TextSize::Normal,
        )?;
        (TITLE_LEFT, 78)
    };
    draw_label(
        ctx,
        Rect::new(left, 0, width, HEADER_HEIGHT),
        &screen.title,
        Rgb565::BLACK,
        Alignment::Left,
        TextSize::Normal,
    )
}

fn draw_body<D: DrawTarget<Color = Rgb565>>(
    ctx: &mut RenderCtx<'_, D>,
    screen: &Screen,
    frame: Option<(Animation, u64)>,
    offset: Point,
) -> Result<(), D::Error> {
    let viewport = Rect::new(0, HEADER_HEIGHT as i32, WIDTH, BODY_HEIGHT);
    let (body_top, available_height) = if screen.success_mark {
        let duration = Animation::Success.duration_ms();
        let elapsed_ms = frame
            .filter(|(animation, _)| *animation == Animation::Success)
            .map_or(duration, |(_, elapsed)| elapsed);
        draw_checkmark(ctx, elapsed_ms)?;
        (38, 14)
    } else {
        (HEADER_HEIGHT, BODY_HEIGHT)
    };
    if screen.activity != Activity::Idle {
        ctx.set_clip(viewport);
        draw_label(
            ctx,
            Rect::new(SIDE_MARGIN, 19, TEXT_WIDTH, 14),
            screen.lines[0]
                .as_ref()
                .map_or("", |line| line.text.as_ref()),
            Rgb565::WHITE,
            Alignment::Center,
            TextSize::Normal,
        )?;
        for x in [55, 62, 69] {
            ctx.fill_rect(Rect::new(x, 39, 3, 3), Rgb565::WHITE)?;
        }
        return Ok(());
    }
    ctx.set_clip(viewport.intersection(Rect::new(
        offset.x,
        body_top as i32 + offset.y,
        WIDTH,
        available_height,
    )));
    let rows = screen
        .lines
        .iter()
        .flatten()
        .take((available_height / 10) as usize);
    let sizes_fit =
        rows.clone().map(|line| line_height(line.size)).sum::<u32>() <= available_height;
    let size = |requested| {
        if sizes_fit {
            requested
        } else {
            TextSize::Normal
        }
    };
    let body_height: u32 = rows.clone().map(|line| line_height(size(line.size))).sum();
    let mut top = body_top + (available_height - body_height) / 2;
    let align = if screen.left_aligned {
        Alignment::Left
    } else {
        Alignment::Center
    };
    for line in rows {
        let size = size(line.size);
        let height = line_height(size);
        draw_label(
            ctx,
            Rect::new(
                SIDE_MARGIN + offset.x,
                top as i32 + offset.y,
                TEXT_WIDTH,
                height,
            ),
            &line.text,
            Rgb565::WHITE,
            align,
            size,
        )?;
        top += height;
    }

    Ok(())
}

fn draw_controls<D: DrawTarget<Color = Rgb565>>(
    ctx: &mut RenderCtx<'_, D>,
    screen: &Screen,
    frame: Option<(Animation, u64)>,
) -> Result<(), D::Error> {
    let bounds = Rect::new(SIDE_MARGIN, CONTROLS_TOP + 1, TEXT_WIDTH, 11);
    ctx.set_clip(bounds);
    let caption = if screen.hold_to_sign {
        Rect::new(bounds.x, bounds.y, bounds.w, 8)
    } else {
        bounds
    };
    draw_label(
        ctx,
        caption,
        &screen.controls,
        Rgb565::WHITE,
        Alignment::Center,
        TextSize::Normal,
    )?;
    if let Some((Animation::Hold, elapsed_ms)) = frame.filter(|_| screen.hold_to_sign) {
        let filled = (u64::from(TEXT_WIDTH) * elapsed_ms.min(SIGN_HOLD_MS) / SIGN_HOLD_MS) as u32;
        if filled != 0 {
            ctx.fill_rect(Rect::new(bounds.x, 62, filled, 2), Rgb565::WHITE)?;
        }
    }
    Ok(())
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
            Animation::Success.duration_ms() - FIRST_STROKE_MS,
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
    size: TextSize,
) -> Result<(), D::Error> {
    let font = if bounds.h < 10 {
        &FONT_5X8
    } else {
        fitting_font(text, bounds.w, size, bounds.h)
    };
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
    let clip = ctx.clip();
    ctx.set_clip(bounds.intersection(clip));
    let result = ctx.draw_embedded_graphics(&label).map(|_| ());
    ctx.set_clip(clip);
    result
}

fn line_height(size: TextSize) -> u32 {
    match size {
        TextSize::Normal => 10,
        TextSize::Wide => 13,
        TextSize::Prominent => 20,
    }
}

fn fitting_font(text: &str, width: u32, size: TextSize, height: u32) -> &'static MonoFont<'static> {
    let chars = text.chars().count();
    if size == TextSize::Prominent && chars <= (width / 10) as usize {
        &FONT_10X20
    } else if size != TextSize::Normal && height >= 13 && chars <= (width / 8) as usize {
        &FONT_8X13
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
    fn slides_start_and_end_on_complete_pages() {
        let earlier = Screen::new("Earlier", [Line::text("First page")], "R: Next");
        let later = Screen::new("Later", [Line::text("Second page")], "L: Back");
        let mut start = Frame::new();
        let mut end = Frame::new();
        let mut actual = Frame::new();
        draw(&mut start, &earlier).unwrap();
        draw(&mut end, &later).unwrap();

        for animation in [
            Animation::SlideLeft,
            Animation::SlideRight,
            Animation::SlideUp,
        ] {
            draw_transition(&mut actual, &earlier, &later, animation, 0).unwrap();
            assert_eq!(actual, start);
            draw_transition(
                &mut actual,
                &earlier,
                &later,
                animation,
                animation.duration_ms(),
            )
            .unwrap();
            assert_eq!(actual, end);
        }
    }

    #[test]
    fn copying_changed_pixels_matches_a_full_render() {
        let screen = Screen::new("Sign", [Line::text("Total 9 sat")], "Hold both").hold_to_sign();
        let mut before = OledFrame::new();
        let mut after = OledFrame::new();
        let mut display = OledFrame::new();
        draw(&mut before, &screen).unwrap();
        copy_changed(&mut display, &OledFrame::new(), &before).unwrap();
        assert_eq!(display, before);

        draw_at(&mut after, &screen, Some((Animation::Hold, 451))).unwrap();
        copy_changed(&mut display, &before, &after).unwrap();
        assert_eq!(display, after);
        assert_eq!(&after.data()[..62 * 16], &before.data()[..62 * 16]);
        copy_changed(&mut display, &after, &before).unwrap();
        assert_eq!(display, before);
    }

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
