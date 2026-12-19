# Behaviors gallery

A gallery of the `ui-behaviors` kit on Rune's Playground. Each widget family has a live story, drawn plainly, with its variants. A column beside the stage shows what a screen reader gets from it.

The kit draws nothing itself. The gallery's look lives in `src/look.rs`, with one neutral palette and one accent. It shows every state a widget can be in. Those are the focus ring, the active row, selected, disabled, expanded and pressed.

## Run it

```sh
cargo gallery
```

The app opens straight into the Playground. It is enabled in release builds too, so `cargo run -p gallery --features window --release` works the same. The alias builds the `gallery` binary with the `window` feature, which brings Rune's Metal backend and its recording tools. Without that feature the crate still builds and tests, so `cargo test --workspace` builds Rune as it did before.

Open a story directly with `cargo gallery --playground "Lists/Tree"`, and pick a variant with `--variant "Multiple"`.

Tab visits buttons as well as fields and lists, whatever the system's keyboard navigation setting. The scripts, the pattern check and the reader's replay all run headless, where Tab visits every control, so the window does the same.

## Run it in a browser

```sh
mise run gallery-web
mise run gallery-serve
```

The first command builds the gallery for the web into `out/gallery-web` with Rune's `scripts/web-build.sh`. It needs the wasm target, which `rustup toolchain install` adds, and Python and the wasm-bindgen CLI, which `mise install` adds. The second serves the folder on http://localhost:8000. Open it in a browser with WebGPU, such as current Chrome, Edge or Safari. WebGPU works over HTTPS, or over plain HTTP on localhost.

On the web the side column makes a variant's report when the variant is first shown. While it makes the report, the page doesn't draw or take input. The ten thousand row tree's report takes about 3.4 seconds, measured in Chrome on an Apple M3 Pro. Every other report takes under 0.2 seconds. The page reads no arguments, so `--playground` and `--variant` don't apply there.

## Stories

| Group | Story | Variants |
| --- | --- | --- |
| Navigation | Tabs | Automatic, Manual, Right to left, Vertical |
| Navigation | Toolbar | Formatting, Right to left, Vertical |
| Navigation | Spatial focus | Board, Disabled skipped |
| Navigation | Navigation menu | Site, Vertical |
| Navigation | Pagination | Results |
| Inputs | Slider | Volume, Price range, Right to left |
| Inputs | Number input | Quantity, Amount, German amount |
| Inputs | Date input | Month first, Day first with bounds, Right to left |
| Inputs | Date and time input | With seconds |
| Inputs | Time input | 12-hour, 24-hour, Korean, Disabled, Read-only |
| Inputs | Inline edit | Crew |
| Inputs | Combobox | Strict, Inline completion |
| Inputs | Async combobox | Search, Without messages |
| Inputs | Command | Inline and palette, Right to left |
| Inputs | Trigger menu | Message, Commands, Task, Tokens |
| Inputs | Select | Coffee, Sold out value |
| Inputs | Radio group | Delivery, Right to left |
| Inputs | Segmented control | Horizontal, Vertical |
| Pickers | Calendar | Single, Range across two months, Right to left, Bookings |
| Pickers | DatePicker | Single, Range, Day-first, Booked out |
| Pickers | Color picker | Area and opacity, Red, green and blue |
| Lists | Native listbox | Single, Banana selected |
| Lists | Virtual listbox | Single, Multiple |
| Lists | Tree | Single, Multiple, Right to left, Checkboxes, Ten thousand rows |
| Lists | Waterfall | Page load, Right to left |
| Lists | Data grid | Sheet, Seats, Right to left |
| Lists | Reorder | Playlist, Right to left, Long list |
| Lists | Tree reorder | Pages, Right to left |
| Lists | Stick to bottom | Build log, Wide threshold |
| Lists | Transfer | Board, Right to left, Several at once |
| Menus | Menu button | Left to right, Right to left |
| Menus | Context menu | Over an area |
| Menus | Menubar | Editor, Right to left, Vertical |
| Overlays | Dialog | Dialog, Alert dialog, Select inside |
| Overlays | Drawer | Move goal |
| Overlays | Popover | Flow |
| Overlays | Tooltip | Two triggers |
| Overlays | Hover card | Profiles |
| Overlays | Toast | Stack |
| Layout | Splitter | Editor, Right to left, Stacked |
| Layout | Carousel | One to a page, Three to a page, Vertical, Rotating |
| Direct manipulation | Move | Stickers, Notes on a grid |
| Direct manipulation | Resize | Frames, Windows |
| Direct manipulation | Image cropper | Free, 16:9 with a least size |
| Direct manipulation | Area | XY pad, Color |
| Direct manipulation | Lasso | Shapes, Photos |
| Direct manipulation | Connect | Schema |
| Direct manipulation | Spans | Day, Week |
| Direct manipulation | Viewport | Whiteboard |
| Disclosure | Accordion | Single, Multiple, One always open |
| Disclosure | Collapsible | Order details |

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

**Pattern check.** The kit's checker runs the widget's WAI-ARIA pattern against a headless runtime of the same story and variant. It drives keys and reads only the accessibility tree. The column shows how many checks passed, or the step that failed with what it expected and what it saw. It then lists the properties the adapter doesn't express, grouped by kind. Variants for behaviors without a WAI-ARIA pattern report "No WAI-ARIA pattern" while still replaying their screen reader script.

**Screen reader.** The story's script is a short list of keys, each with a label. The column replays it on a fresh headless runtime, the same replay R plays on the stage. After each step it shows what a reader is on. That is the focused node, or the active descendant it names. It shows the node's role, name, value, description and states, its place as "k of n", its level, and anything the window's announcer said.

In the window both are computed one variant at a time off the UI thread, starting when the app starts. The reader does the opened story first, then every story's first variant, then every second one, and so on. The variant on the stage moves to the front of the queue. The column says "Checking…" until its report is in. The stage, the checker and the replay all build from the same init, view, variants and script, so they can't drift apart.

The ten thousand row tree's check takes about 25 seconds in a debug build. It walks the first and last hundred rows with Down and Up, not all of them.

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

- **Keycaps show only keys sent through a script.** Rune draws keycaps from a `--script` file's events, not from the keys R presses. That is why the videos send real keys.
- **A story has no app-level key handler.** The Playground gives a story's stage no `on_key`, so `Window::on_key` never runs there. A key nothing focused takes goes unheard. Keys inside an open modal don't reach the layer's root either. The Select inside a dialog puts the app's own shortcut on the list's options as well, because they hold focus while it is open.
