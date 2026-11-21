//! `cargo gallery`: the behaviors kit's gallery in a window, opened on the playground.

use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let story = args
        .iter()
        .position(|a| a == "--playground")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"));
    let app = gallery::app();
    // Each stored report wakes the window, so the column shows it without input. A story's own
    // `wake_after` can't do that once the window rests. A resting window's timer runs only the
    // app's poll, never the open story's, and the app's poll has nothing new. A wake from
    // another thread draws a whole frame, which polls the story.
    let handle = app.handle();
    gallery::reader::start_with(story.map(String::as_str), move || handle.wake());
    // The same wake keeps a story's own timers running while the stage is active. A headless
    // run steps its frames itself, so there the ticker calls nothing.
    let handle = app.handle();
    gallery::ticker::start(move || {
        if rune::tooling::headless_run().is_none() {
            handle.wake();
        }
    });
    // A headless recording of the whole window shows the reader column, and its virtual clock
    // won't wait for the reader's thread, so it waits here, before the app starts. A still of
    // the stage alone shows no column and needs no wait.
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let shows_column = has("--video")
        || has("--out")
        || has("--strip")
        || (has("--snap") && has("--whole-window"));
    if shows_column {
        let ready = match story {
            Some(story) => gallery::reader::wait_story(story, Duration::from_secs(600)),
            None => gallery::reader::wait_all(Duration::from_secs(600)),
        };
        if !ready {
            eprintln!("gallery: some reports weren't ready; their columns say Checking…");
        }
    }
    app.run();
}
