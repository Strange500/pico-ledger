//! Pixel layout for the 128 × 64 SSD1306. A different display can consume
//! the same `Screen` with its own renderer.

use embedded_graphics::{
    draw_target::DrawTarget,
    mono_font::{
        ascii::{FONT_10X20, FONT_5X8, FONT_6X10},
        MonoFont,
    },
    pixelcolor::{BinaryColor, Rgb565, RgbColor},
};
use embedded_gui::{
    adapter::DrawTargetColorExt,
    geometry::Rect,
    render::{RenderCtx, TextAlign, TextStyle, VerticalAlign},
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

/// Draw a complete frame into the supplied buffer. The driver owns flushing it.
pub fn draw<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &Screen,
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
    let header = TextStyle::new(Rgb565::BLACK)
        .with_font(&FONT_6X10)
        .with_vertical_align(VerticalAlign::Middle);
    ctx.draw_text_in(Rect::new(SIDE_MARGIN, 0, 42, HEADER_HEIGHT), brand, header)?;
    let title_bounds = Rect::new(TITLE_LEFT, 0, 78, HEADER_HEIGHT);
    ctx.draw_text_in(
        title_bounds,
        &screen.title,
        header.with_font(fitting_font(&screen.title, title_bounds.w, false)),
    )?;

    let rows = screen.lines.iter().flatten();
    let allow_prominent = rows
        .clone()
        .map(|line| line_height(line.prominent))
        .sum::<u32>()
        <= BODY_HEIGHT;
    let body_height: u32 = rows
        .clone()
        .map(|line| line_height(line.prominent && allow_prominent))
        .sum();
    let mut top = HEADER_HEIGHT + (BODY_HEIGHT - body_height) / 2;
    let align = if screen.left_aligned {
        TextAlign::Left
    } else {
        TextAlign::Center
    };
    let foreground = TextStyle::new(Rgb565::WHITE).with_vertical_align(VerticalAlign::Middle);
    for line in rows {
        let prominent = line.prominent && allow_prominent;
        let height = line_height(prominent);
        ctx.draw_text_in(
            Rect::new(SIDE_MARGIN, top as i32, TEXT_WIDTH, height),
            &line.text,
            foreground
                .with_align(align)
                .with_font(fitting_font(&line.text, TEXT_WIDTH, prominent)),
        )?;
        top += height;
    }

    ctx.draw_text_in(
        Rect::new(SIDE_MARGIN, CONTROLS_TOP + 1, TEXT_WIDTH, 11),
        &screen.controls,
        foreground
            .with_align(TextAlign::Center)
            .with_font(fitting_font(&screen.controls, TEXT_WIDTH, false)),
    )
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
