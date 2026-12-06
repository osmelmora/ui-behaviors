//! The gallery's plain look: a neutral palette, one accent, and the few shapes every story
//! draws with. The kit draws nothing, so every state a widget can be in shows here: the focus
//! ring, the active row, selected, disabled, expanded and pressed.

use std::ops::Range;

use rune::tok::TextStyle;
use rune::{Align, Color, Cx, El, KeyEvent, Span, Tx, col, el, oklch, row, text};
use ui_behaviors::RowKind;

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

/// A story's page: its widget and the fixture controls around it, on the page colour. Changes
/// inside it land at once. A value whose words change would otherwise ease its width over a
/// dozen frames, and the pattern check waits for a still tree after every key.
pub fn page(p: Pal, title: &str, note: &str) -> El {
    col()
        .instant_changes()
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(14.0)
        .fill(p.page)
        .child(text(title.to_owned()).font(TITLE).color(p.text))
        .children((!note.is_empty()).then(|| caption(p, note)))
}

pub fn caption(p: Pal, words: &str) -> El {
    text(words.to_owned()).font(SMALL).color(p.muted).wrap()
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
pub fn stop<S: 'static>(p: Pal, key: &str, words: &str) -> El {
    button(p, words)
        .key(key)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false)
}

/// A text field's look, on the input an adapter or a story makes. The caller sets its width.
/// Rune draws an input's line at the top of its box, so the field centres the line in its
/// height, whatever line height the input's font lays out.
pub fn field(p: Pal, input: El) -> El {
    input
        .h(CONTROL)
        .px(8.0)
        .align_y(Align::Center)
        .radius(RADIUS)
        .fill(p.sunken)
        .color(p.text)
        .focus_within_ring(2.0, 0.0, p.accent)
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

/// One row's look in a list, menu or tree. `selected` shows a check on a soft accent fill,
/// `active` is the keyboard's row when focus sits elsewhere (an inset ring), and `disabled`
/// dims the words.
pub fn list_row(p: Pal, words: &str, selected: bool, active: bool, disabled: bool) -> El {
    marked_row(p, words, &[], selected, active, disabled)
}

/// A [`list_row`] with the byte ranges `marked` of its words in bold, as a combobox marks what
/// the typed text matched.
pub fn marked_row(
    p: Pal,
    words: &str,
    marked: &[Range<usize>],
    selected: bool,
    active: bool,
    disabled: bool,
) -> El {
    let bold = marked
        .iter()
        .map(|range| Span::new(range.start, range.end).bold());
    let ink = if disabled { p.faint } else { p.text };
    let base = row()
        .w_full()
        .h(ROW)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        .fill(if selected {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .press(p.press)
        .child(
            text(if selected { "✓" } else { "" })
                .font(SMALL_STRONG)
                .color(p.accent)
                .w(12.0),
        )
        .child(
            text(words.to_owned())
                .font(BODY)
                .color(ink)
                .spans(bold.collect::<Vec<_>>()),
        );
    let base = if disabled { base } else { base.hover(p.hover) };
    if active {
        base.outline(2.0, -2.0, p.accent)
    } else {
        base
    }
}

/// A row of a grouped list by its kind: an option as [`list_row`] draws it, a group header's
/// words small and muted, or a separator's line, each one row tall.
pub fn any_row(
    p: Pal,
    kind: RowKind,
    words: &str,
    selected: bool,
    active: bool,
    disabled: bool,
) -> El {
    match kind {
        RowKind::Choice => list_row(p, words, selected, active, disabled),
        RowKind::GroupHeader => row()
            .w_full()
            .h(ROW)
            .px(8.0)
            .center_y()
            .child(text(words.to_owned()).font(SMALL_STRONG).color(p.faint)),
        RowKind::Separator => row()
            .w_full()
            .h(ROW)
            .px(8.0)
            .center_y()
            .child(el().w_full().h(1.0).fill(p.line)),
    }
}

/// The fill Rune paints on a menu's or a select's focused row (`focus_highlight`).
pub fn highlight(p: Pal) -> Color {
    p.accent.alpha(0.28)
}

/// The space between the rows on a [`surface`].
const SURFACE_GAP: f32 = 1.0;

/// A floating surface: a popup's panel or a dialog's card.
pub fn surface(p: Pal) -> El {
    col()
        .padding(4.0)
        .gap(SURFACE_GAP)
        .radius(8.0)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .shadow(4.0, 18.0, Color::BLACK.alpha(0.18))
}

/// The box around a group's rows on a [`surface`], spaced as the surface spaces its own rows.
pub fn surface_group() -> El {
    col().w_full().gap(SURFACE_GAP)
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
            el().key(key)
                .role("status")
                .label(value.clone())
                .w(30.0)
                .child(text(value).font(SMALL_STRONG).color(p.text).w(30.0)),
        )
}

/// The app's callback log, one line per call, as the pattern check reads it: the element's
/// name is the lines, and the words show them in a row.
pub fn log(p: Pal, key: &'static str, caption_words: &str, lines: &[&str]) -> El {
    let shown = if lines.is_empty() {
        "none yet".to_owned()
    } else {
        lines.join(", ")
    };
    row()
        .gap(4.0)
        .center_y()
        .child(text(caption_words.to_owned()).font(SMALL).color(p.muted))
        .child(
            el().key(key)
                .role("status")
                .label(lines.join("\n"))
                .w(360.0)
                // Hidden from readers: an empty log's name would otherwise fall back to these
                // words, and the log is named by its lines alone.
                .child(
                    text(shown)
                        .font(SMALL_STRONG)
                        .color(p.text)
                        .w(360.0)
                        .truncate()
                        .a11y_hidden(),
                ),
        )
}

/// A button named by how often it was pressed, which a popup never covers: the pattern check
/// presses it to prove a press that closes a popup reaches nothing.
pub fn outside<S: 'static>(p: Pal, presses: usize, press: fn(&mut S)) -> El {
    button(p, &format!("Outside the popup, pressed {presses}"))
        .w(240.0)
        .key("outside")
        .role("button")
        .label(presses.to_string())
        .on_press(press)
}

/// What a menu row shows at its start: nothing, a checkbox's check, or a radio's dot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Check(bool),
    Radio(bool),
}

/// One menu row. `active` is the row the keyboard or pointer is on, or whose submenu is open,
/// filled with the accent, and `submenu` is whether it opens one, `Some(open)`.
pub fn menu_row(
    p: Pal,
    words: &str,
    mark: Mark,
    active: bool,
    disabled: bool,
    submenu: Option<bool>,
) -> El {
    let ink = match (active, disabled) {
        (_, true) => p.faint,
        (true, false) => p.on_accent,
        (false, false) => p.text,
    };
    let lead = match mark {
        Mark::Check(true) => "✓",
        Mark::Radio(true) => "●",
        _ => "",
    };
    // One glyph both ways: Rune mirrors it in a right to left run.
    let chevron = if submenu.is_some() { "›" } else { "" };
    row()
        .w_full()
        .h(ROW)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        .fill(if active && !disabled {
            p.accent
        } else if active {
            p.sunken
        } else {
            Color::TRANSPARENT
        })
        .press(p.press)
        .child(text(lead).font(SMALL_STRONG).color(ink).w(12.0))
        .child(text(words.to_owned()).font(BODY).color(ink).grow(1.0))
        .child(text(chevron).font(STRONG).color(ink).w(10.0))
}
