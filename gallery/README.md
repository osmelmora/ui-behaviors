# Behaviors gallery

A gallery of the `behaviors` kit on Rune's Playground. Each widget family has a live story, drawn plainly, with its variants. A column beside the stage shows what a screen reader gets from it.

The kit draws nothing itself. The gallery's look lives in `src/look.rs`, with one neutral palette and one accent. It shows every state a widget can be in. Those are the focus ring, the active row, selected, disabled, expanded and pressed.

## Run it

```sh
cargo gallery
```

The app opens straight into the Playground. It is enabled in release builds too, so `cargo run -p gallery --features window --release` works the same. The alias builds the `gallery` binary with the `window` feature, which brings Rune's Metal backend and its recording tools. Without that feature the crate still builds and tests, so `cargo test --workspace` builds Rune as it did before.

Open a story directly with `cargo gallery --playground "Lists/Tree"`, and pick a variant with `--variant "Multiple"`.

Tab visits buttons as well as fields and lists, whatever the system's keyboard navigation setting. The scripts, the pattern check and the reader's replay all run headless, where Tab visits every control, so the window does the same.

## Stories

| Group | Story | Variants |
| --- | --- | --- |
| Navigation | Tabs | Automatic, Manual, Right to left, Vertical |
| Inputs | Slider | Volume, Price range, Right to left |
| Inputs | Combobox | Strict, Inline completion |
| Inputs | Select | Coffee, Sold out value |
| Lists | Native listbox | Single, Banana selected |
| Lists | Virtual listbox | Single, Multiple |
| Lists | Tree | Single, Multiple, Right to left, Ten thousand rows |
| Menus | Menu button | Left to right, Right to left |
| Menus | Context menu | Over an area |
| Overlays | Dialog | Dialog, Alert dialog, Select inside |
| Overlays | Popover | Flow |
| Overlays | Tooltip | Two triggers |

A story starts on its first variant. The tree's shared drive loads its files about a second after it opens, and its Finish, Fail and Unload buttons drive the load by hand.

## Playground keys

| Key | What it does |
| --- | --- |
| ⌘⇧D | Opens and closes the Playground. Ctrl+Shift+D off macOS. |
| ↑ ↓ | Walk the story list. In the side column they move between its controls. |
| 1 to 9 | Pick a variant, which makes the story again on it. |
| R | Replays the story's script on the stage. |
| Tab | Moves from the list to the side column. Shift+Tab moves to the stage. |
| Esc | Leaves the stage for the list, once the story has no use for it. |

A click in a column gives it the keyboard. On the stage every key is the story's.

## The side column

The column has two parts. Every word in it comes from Rune's accessibility tree or from the kit's `check_pattern`.

**Pattern check.** The kit's checker runs the widget's WAI-ARIA pattern against a headless runtime of the same story and variant. It drives keys and reads only the accessibility tree. The column shows how many checks passed, or the step that failed with what it expected and what it saw. It then lists the properties this Rune revision can't express, grouped by kind.

**Screen reader.** The story's script is a short list of keys, each with a label. The column replays it on a fresh headless runtime, the same replay R plays on the stage. After each step it shows what a reader is on. That is the focused node, or the active descendant it names. It shows the node's role, name, value, description and states, its place as "k of n", its level, and anything the window's announcer said.

Both are computed on one background thread, started when the app starts. It does the opened story first, then every story's first variant, then every second one, and so on. The column says "Checking…" until its report is in. The stage, the checker and the replay all build from the same init, view, variants and script, so they can't drift apart.

The ten thousand row tree's check takes about 25 seconds in a debug build. It walks the first and last hundred rows with Down and Up, not all of them.

The multiple selection virtual listbox shows 0 checks. At this revision the kit's checker has no behavior check for a multiple selection listbox, only the property Rune can't express.

## Captures

```sh
./gallery/capture.sh
```

It writes the media in `gallery/media`.
- **Stills.** One still per story, named by the story's slug, such as `lists-tree.png`. Each is the stage alone at a moment its script has reached, so popups show open.
- **Videos.** Five videos of the whole window with keycaps. They show a tree walk with a lazy branch loading, a combobox filtering as you type, a menu opening its submenus, slider keys, and an alert dialog refusing Escape and giving focus back.

A video's script sends the variant's keys as real input. The `video_script` example writes that script from the story's own steps. So every keycap in a video is a key that reached the stage. In a recording whose script sends keys, R only focuses where the script starts.

Recordings need `ffmpeg` on `PATH`. A whole-window recording waits for its story's reports before it starts, so its column is filled in.

![Tabs](media/navigation-tabs.png)
![Tree](media/lists-tree.png)
![Menu button](media/menus-menu-button.png)

## Playground limits

These are Rune's Playground, not the kit's. In an app, where `Layer::mount` is the window's root, none of them apply.

- **A dialog's focus trap leaks on the stage.** On the Playground stage, Tab past a dialog's last control reaches the side column. Rune's modal trap holds every element from the modal onward in tree order, and the Playground lays the side column out after the stage. Escape still closes the dialog, and focus still goes back to its button. In an app, where `Layer::mount` is the window root, the trap holds. `tests/stage_modal_trap.rs` shows it with Rune alone, and `tests/popups.rs` pins it for the Dialog story.
- **Keycaps show only keys sent through a script.** Rune draws keycaps from a `--script` file's events, not from the keys R presses. That is why the videos send real keys.
- **A resting window would stop a story's timers, so a ticker keeps them going.** When a shown window rests, a due timer runs only the app's own poll, never the open story's, and spends the deadline either way. Left alone, R would stall after its first step, the tree's shared drive would never load, and a tooltip would never open under a still pointer. So the gallery runs a ticker thread beside the reader. While the stage is active it wakes the window every 50 ms, and each wake draws a whole frame, which runs the story's poll and its due steps. The stage stays active for 2 s after any input, and through the end of a replay. After that the thread sleeps and calls nothing, so a resting gallery costs nothing. The reader's thread also wakes the window after each report it stores, so the column fills in by itself. Headless runs and tests step their own frames and need neither.
- **A story has no app-level key handler.** The Playground gives a story's stage no `on_key`, so `Window::on_key` never runs there. A key nothing focused takes goes unheard. Keys inside an open modal don't reach the layer's root either. The Select inside a dialog puts the app's own shortcut on the list's options as well, because they hold focus while it is open.
