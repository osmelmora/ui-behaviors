//! `cargo gallery`: the behaviors kit's gallery in a window, opened on the playground.

use std::time::Duration;

fn main() {
    gallery::reader::start();
    // A headless capture renders on a virtual clock that won't wait for the reader's thread, so
    // it waits here, before the app starts, and its frames show every report.
    let capture =
        std::env::args().any(|a| matches!(a.as_str(), "--snap" | "--video" | "--out" | "--strip"));
    if capture && !gallery::reader::wait_all(Duration::from_secs(600)) {
        eprintln!("gallery: some reports weren't ready; their columns say Checking…");
    }
    gallery::app().run();
}
