use alloc::format;
use buoyant::{
    layout::Alignment,
    view::{padding::Edges, prelude::*, shape::Rectangle, Divider, Text, VStack, View},
};
use embedded_graphics::{mono_font::ascii::FONT_6X10, pixelcolor::BinaryColor};

use crate::ui::state::AppModel;

/// The OLED reserves 12 pixels for the header, 40 for content and 12 for controls.
pub(super) fn screen(
    title: impl AsRef<str> + Clone,
    content: impl View<BinaryColor, AppModel>,
    controls: impl AsRef<str> + Clone,
) -> impl View<BinaryColor, AppModel> {
    let brand = if cfg!(feature = "test-mode") {
        "TEST"
    } else {
        "PICO"
    };
    let header = format!("{brand} / {}", title.as_ref());

    VStack::new((
        Text::new(header, &FONT_6X10)
            .foreground_color(BinaryColor::Off)
            .padding(Edges::Horizontal, 4)
            .frame_sized(128, 12)
            .with_alignment(Alignment::Leading)
            .background_color(BinaryColor::On, Rectangle),
        content.frame_sized(120, 40),
        Divider::new(1),
        Text::new(controls, &FONT_6X10).frame_sized(120, 11),
    ))
}
