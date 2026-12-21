use alloc::borrow::Cow;

pub const SIGN_HOLD_MS: u64 = 900;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Idle,
    Working,
    Receiving,
}

/// Content and emphasis for one UI screen, independent of fonts and pixels.
#[derive(PartialEq, Eq)]
pub struct Screen {
    pub title: Cow<'static, str>,
    pub lines: [Option<Line>; 4],
    pub controls: Cow<'static, str>,
    pub left_aligned: bool,
    pub success_mark: bool,
    pub paged: bool,
    pub hold_to_sign: bool,
    pub activity: Activity,
    pub full_title: bool,
}

#[derive(PartialEq, Eq)]
pub struct Line {
    pub text: Cow<'static, str>,
    pub size: TextSize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextSize {
    Normal,
    Wide,
    Prominent,
}

impl Line {
    pub fn text(text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            text: text.into(),
            size: TextSize::Normal,
        }
    }

    pub fn wide(text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            text: text.into(),
            size: TextSize::Wide,
        }
    }

    pub fn prominent(text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            text: text.into(),
            size: TextSize::Prominent,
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
            paged: false,
            hold_to_sign: false,
            activity: Activity::Idle,
            full_title: false,
        }
    }

    pub fn left_aligned(mut self) -> Self {
        self.left_aligned = true;
        self
    }

    pub fn full_title(mut self) -> Self {
        self.full_title = true;
        self
    }

    pub fn success(mut self) -> Self {
        self.success_mark = true;
        self
    }

    pub fn paged(mut self) -> Self {
        self.paged = true;
        self
    }

    pub fn hold_to_sign(mut self) -> Self {
        self.hold_to_sign = true;
        self
    }

    pub fn working(mut self) -> Self {
        self.activity = Activity::Working;
        self
    }

    pub fn receiving(mut self) -> Self {
        self.activity = Activity::Receiving;
        self
    }
}
