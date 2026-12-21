use alloc::borrow::Cow;

/// Content and emphasis for one UI screen, independent of fonts and pixels.
pub struct Screen {
    pub title: Cow<'static, str>,
    pub lines: [Option<Line>; 4],
    pub controls: Cow<'static, str>,
    pub left_aligned: bool,
    pub success_mark: bool,
}

pub struct Line {
    pub text: Cow<'static, str>,
    pub prominent: bool,
}

impl Line {
    pub fn text(text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            text: text.into(),
            prominent: false,
        }
    }

    pub fn prominent(text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            text: text.into(),
            prominent: true,
        }
    }
}

impl Screen {
    pub fn new<const N: usize>(
        title: impl Into<Cow<'static, str>>,
        lines: [Line; N],
        controls: impl Into<Cow<'static, str>>,
    ) -> Self {
        const { assert!(N <= 4, "a screen has at most four body lines") };
        let mut lines = lines.into_iter();
        Self {
            title: title.into(),
            lines: core::array::from_fn(|_| lines.next()),
            controls: controls.into(),
            left_aligned: false,
            success_mark: false,
        }
    }

    pub fn left_aligned(mut self) -> Self {
        self.left_aligned = true;
        self
    }

    pub fn success(mut self) -> Self {
        self.success_mark = true;
        self
    }
}
