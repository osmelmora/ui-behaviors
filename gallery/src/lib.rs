//! A gallery of the ui-behaviors kit on Rune's Playground: one live story per widget family, drawn
//! plainly, with a side column showing what a screen reader gets from it.

pub mod look;
pub mod reader;
pub mod script;
pub mod stories;
pub mod story;

use rune::{App, AppSpec, Cx, El, Playground, Tx, col, text};

/// The app's own state: a page behind the playground, which opens at launch.
#[derive(Default)]
pub struct Root {
    opened: bool,
}

fn init() -> Root {
    Root::default()
}

fn view(_: &Root, cx: &mut Cx<Root>) -> El {
    let p = look::pal(cx);
    col()
        .w_full()
        .h_full()
        .center()
        .gap(8.0)
        .fill(p.page)
        .child(text("Behaviors gallery").font(look::TITLE).color(p.text))
        .child(look::caption(p, "⌘⇧D opens the playground."))
}

/// Opens the playground on the first frame, so the app starts in it.
fn poll(s: &mut Root, _: f64, tx: &mut Tx) -> bool {
    if s.opened {
        return false;
    }
    s.opened = true;
    tx.open_playground();
    true
}

pub fn spec() -> AppSpec<Root> {
    AppSpec {
        poll: Some(poll),
        ..AppSpec::new("Behaviors gallery", (1400.0, 860.0), init, view)
    }
}

/// Every story, enabled in release builds too, with a side column wide enough for the reader.
pub fn playground() -> Playground<Root> {
    let mut playground = Playground::<Root>::new()
        .enabled(true)
        .widths(|| (200.0, 360.0), |_, _| {});
    for entry in stories::all() {
        playground = entry.add_to(playground);
    }
    playground
}

/// The app: its page, and the playground over it.
pub fn app() -> App<Root> {
    // Tab visits buttons too, whatever the system's keyboard navigation setting. The scripts,
    // the pattern check and the reader's replay all run headless, where it is on, so with it
    // off a window's Tab would skip the buttons they step to.
    App::new(spec())
        .playground(playground())
        .tab_visits_controls(true)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    let app = app();
    let handle = app.handle();
    reader::start_with(None, move || handle.wake());
    app.run();
}
