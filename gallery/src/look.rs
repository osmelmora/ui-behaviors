//! The gallery's plain look: a neutral palette, one accent, and the few shapes every story
//! draws with. The kit draws nothing, so every state a widget can be in shows here: the focus
//! ring, the active row, selected, disabled, expanded and pressed.

use rune::tok::TextStyle;
use rune::{Color, Cx, El, KeyEvent, Tx, col, el, oklch, row, text};

pub const BODY: TextStyle = TextStyle::new(13.0, 400.0);
pub const STRONG: TextStyle = TextStyle::new(13.0, 600.0);
pub const SMALL: TextStyle = TextStyle::new(11.5, 400.0);
pub const SMALL_STRONG: TextStyle = TextStyle::new(11.5, 600.0);
pub const TITLE: TextStyle = TextStyle::new(15.0, 600.0);

/// Row and control heights.
pub const ROW: f32 = 28.0;
pub const CONTROL: f32 = 30.0;
pub const RADIUS: f32 = 6.0;

/// One appearance's colours.
#[derive(Clone, Copy, Debug)]
pub struct Pal {
    pub page: Color,
    pub surface: Color,
    pub sunken: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub hover: Color,
    pub press: Color,
    pub scrim: Color,
}

const LIGHT: Pal = Pal {
    page: Color {
        r: 0.955,
        g: 0.955,
        b: 0.955,
        a: 1.0,
    },
    surface: Color::WHITE,
    sunken: Color {
        r: 0.90,
        g: 0.90,
        b: 0.90,
        a: 1.0,
    },
    line: Color {
        r: 0.74,
        g: 0.74,
        b: 0.74,
        a: 1.0,
    },
    text: Color {
        r: 0.012,
        g: 0.012,
        b: 0.012,
        a: 1.0,
    },
    muted: Color {
        r: 0.21,
        g: 0.21,
        b: 0.21,
        a: 1.0,
    },
    faint: Color {
        r: 0.42,
        g: 0.42,
        b: 0.42,
        a: 1.0,
    },
    accent: Color::TRANSPARENT,
    accent_soft: Color::TRANSPARENT,
    on_accent: Color::WHITE,
    hover: Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.05,
    },
    press: Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.14,
    },
    scrim: Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.28,
    },
};

const DARK: Pal = Pal {
    page: Color {
        r: 0.016,
        g: 0.016,
        b: 0.016,
        a: 1.0,
    },
    surface: Color {
        r: 0.03,
        g: 0.03,
        b: 0.03,
        a: 1.0,
    },
    sunken: Color {
        r: 0.008,
        g: 0.008,
        b: 0.008,
        a: 1.0,
    },
    line: Color {
        r: 0.12,
        g: 0.12,
        b: 0.12,
        a: 1.0,
    },
    text: Color {
        r: 0.92,
        g: 0.92,
        b: 0.92,
        a: 1.0,
    },
    muted: Color {
        r: 0.55,
        g: 0.55,
        b: 0.55,
        a: 1.0,
    },
    faint: Color {
        r: 0.30,
        g: 0.30,
        b: 0.30,
        a: 1.0,
    },
    accent: Color::TRANSPARENT,
    accent_soft: Color::TRANSPARENT,
    on_accent: Color::WHITE,
    hover: Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 0.03,
    },
    press: Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 0.09,
    },
    scrim: Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.5,
    },
};

/// The palette for the stage's appearance.
pub fn pal<S>(cx: &Cx<S>) -> Pal {
    let dark = cx.system_dark();
    let base = if dark { DARK } else { LIGHT };
    Pal {
        accent: oklch(if dark { 0.66 } else { 0.55 }, 0.17, 255.0),
        accent_soft: oklch(
            if dark { 0.32 } else { 0.92 },
            if dark { 0.07 } else { 0.04 },
            255.0,
        ),
        ..base
    }
}

/// A story's page: its widget and the fixture controls around it, on the page colour.
pub fn page(p: Pal, title: &str, note: &str) -> El {
    col()
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(14.0)
        .fill(p.page)
        .child(text(title.to_owned()).font(TITLE).color(p.text))
        .children((!note.is_empty()).then(|| caption(p, note)))
}

pub fn caption(p: Pal, words: &str) -> El {
    text(words.to_owned()).font(SMALL).color(p.muted)
}

pub fn label(p: Pal, words: &str) -> El {
    text(words.to_owned()).font(BODY).color(p.text)
}

/// A plain button's look: the caller adds key, role, label and handlers. Keyboard focus draws
/// the accent ring and a press darkens it.
pub fn button(p: Pal, words: &str) -> El {
    row()
        .h(CONTROL)
        .px(12.0)
        .center()
        .radius(RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .hover(p.hover)
        .press(p.press)
        .focus_ring(2.0, 2.0, p.accent)
        .child(text(words.to_owned()).font(BODY).color(p.text))
}

/// A focusable button that stays a Tab stop with Full Keyboard Access off, where Rune skips a
/// control with no key handler. It takes no key itself.
pub fn stop<S: 'static>(p: Pal, key: &'static str, words: &str) -> El {
    button(p, words)
        .key(key)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false)
}

/// A trigger that opens a popup: a button with a chevron, pointing down while closed and up
/// while open.
pub fn trigger(p: Pal, words: &str, open: bool, width: f32) -> El {
    row()
        .w(width)
        .h(CONTROL)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .justify_between()
        .radius(RADIUS)
        .fill(if open { p.accent_soft } else { p.surface })
        .outline(1.0, 0.0, if open { p.accent } else { p.line })
        .hover(p.hover)
        .press(p.press)
        .focus_ring(2.0, 2.0, p.accent)
        .child(text(words.to_owned()).font(BODY).color(p.text))
        .child(text(if open { "▴" } else { "▾" }).font(BODY).color(p.muted))
}

/// One row's look in a list, menu or tree. `active` is the keyboard's row (a ring, since
/// focus may sit elsewhere), `selected` fills it with the accent, and `disabled` dims it.
pub fn list_row(p: Pal, words: &str, selected: bool, active: bool, disabled: bool) -> El {
    let ink = match (selected, disabled) {
        (_, true) => p.faint,
        (true, false) => p.on_accent,
        (false, false) => p.text,
    };
    let fill = match (selected, disabled) {
        (true, false) => p.accent,
        (true, true) => p.sunken,
        (false, _) => Color::TRANSPARENT,
    };
    let base = row()
        .w_full()
        .h(ROW)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(4.0)
        .fill(fill)
        .press(p.press)
        .child(
            text(if selected { "✓" } else { " " })
                .font(SMALL_STRONG)
                .color(ink)
                .w(10.0),
        )
        .child(text(words.to_owned()).font(BODY).color(ink));
    let base = if disabled { base } else { base.hover(p.hover) };
    if active {
        base.outline(2.0, -2.0, if selected { p.on_accent } else { p.accent })
    } else {
        base
    }
}

/// A floating surface: a popup's panel or a dialog's card.
pub fn surface(p: Pal) -> El {
    col()
        .padding(4.0)
        .gap(1.0)
        .radius(8.0)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .shadow(4.0, 18.0, Color::BLACK.alpha(0.18))
}

/// A line of fixture readouts under a story: counts the pattern check reads, which a person
/// can read too.
pub fn readouts() -> El {
    row().gap(14.0).pt(4.0).center_y()
}

/// One fixture readout: an element named by its value, as the pattern check reads it, with its
/// caption beside.
pub fn readout(p: Pal, key: &'static str, caption_words: &str, value: impl ToString) -> El {
    let value = value.to_string();
    row()
        .gap(4.0)
        .center_y()
        .child(text(caption_words.to_owned()).font(SMALL).color(p.muted))
        .child(
            // A fixed width: Rune eases a text's width when its words change, and a tree that
            // keeps moving never settles for the pattern check.
            el().key(key)
                .role("status")
                .label(value.clone())
                .w(30.0)
                .child(text(value).font(SMALL_STRONG).color(p.text).w(30.0)),
        )
}
