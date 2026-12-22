//! Prints a story variant's script as a `--script` file of real key events, for a recording:
//! `cargo run -p gallery --example video_script -- "Lists/Tree" "Single" > tree.json`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, variant] = args.as_slice() else {
        eprintln!("usage: video_script <story path> <variant name>");
        std::process::exit(2);
    };
    let entry = gallery::stories::all()
        .into_iter()
        .find(|e| e.path() == path)
        .unwrap_or_else(|| {
            eprintln!("no story {path:?}");
            std::process::exit(2);
        });
    let Some(i) = entry.variant_names().iter().position(|v| v == variant) else {
        eprintln!(
            "{path} has no variant {variant:?}; it has {:?}",
            entry.variant_names()
        );
        std::process::exit(2);
    };
    let file = gallery::script::script_file(entry.script(i));
    println!(
        "{}",
        rune::rune_json::to_string_pretty(&file).expect("json")
    );
}
