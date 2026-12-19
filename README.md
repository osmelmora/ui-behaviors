# ui-behaviors

How UI widgets behave, without how they look: keyboard, focus, selection, typeahead, popups and
accessibility for the widgets of the [WAI-ARIA Authoring Practices], in Rust.

- **`ui-behaviors`** holds the state machines. It draws nothing and depends on nothing. A host,
  such as an adapter for a UI toolkit, feeds it inputs and carries out what it returns.
- **`rune-ui-behaviors`** binds them to [Rune] core. It builds each widget's element tree, wires
  its keys, focus and accessibility, and leaves every pixel to the app. Its `testing` module
  checks an app's widgets against the WAI-ARIA patterns.

<p>
  <img src="gallery/media/menus-menu-button.png" width="49%" alt="A menu button open on a menu with two open submenus">
  <img src="gallery/media/lists-tree.png" width="49%" alt="A tree with expanded folders and a loaded shared drive">
</p>

The pictures are from the gallery, which draws every widget plainly (`cargo gallery`, below).
The gallery also builds for the web, and https://osmelmora.github.io/ui-behaviors/ runs it in a
browser with WebGPU.

## Widgets

| Widget | What it is |
| --- | --- |
| `NativeListbox` | A listbox with every row mounted, on Rune core's own listbox keys. None or one selected. |
| `VirtualListbox` | A listbox of any length over virtual rows, with one Tab stop and an active descendant. None, one or many selected. The rows share one height: a plain list whose rows have their own heights uses Rune's `El::virtual_rows` with `virtual_row_heights`. |
| `Select` | A trigger that opens a listbox of options. |
| `MenuButton` | A trigger that opens a menu, with submenus to any depth. |
| `ContextMenu` | The same menu, opened from an area by a right-click, the Menu key or Shift+F10. |
| `Menubar` | A row of items with one Tab stop, each opening the same menu, with the arrows and the pointer moving between menus. |
| `Dialog` | A modal dialog or alert, centered or aligned to the top. Use `Dialog::without_trigger()` for an `AppDialog` that a shortcut or app event opens. Closing it restores the previous focus. |
| `Drawer` | A dialog against an edge of the window that rests on snap points, follows a drag that can dismiss it, and has a handle. |
| `Popover` | A popup of the app's own content, non-modal unless made modal. |
| `Combobox` | A text field with a list of options that typing filters, with or without inline completion, or that load for the typed text. |
| Autocomplete | A search box that suggests: the text is the value, a suggestion only fills it in, and Enter submits what was typed, spaces and all. A `Combobox` over `Combobox::free_text`. |
| `Command` | A search field over an always-open list of commands that typing ranks, with pages, and its palette form in a dialog a shortcut opens. |
| `TriggerMenu` | Suggestions at the caret of a text field after a trigger such as `@` or `/`, with arguments, loaded items and ghost text. For mentions, files or commands inside text, give `TriggerMenu` a rich `TextEdit` and insert tokens from `on_select`. Rune's field keeps each token whole. |
| `Tooltip` | A hint beside a trigger, on hover and keyboard focus. |
| `HoverCard` | A preview beside a link, on hover and keyboard focus, whose content Tab reaches. Several links can share one card. |
| `NavigationMenu` | A site's navigation: a bar of links and triggers, each trigger showing a panel of links, one at a time. |
| `Pagination` | A list of page numbers that holds as many entries on every page, with First, Previous, Next and Last, that reads which page is current. |
| `Toaster` | Short messages that stack in a corner, are read to a screen reader, and close on their own. |
| `Tabs` | A strip of tabs and the selected tab's panel, with automatic or manual activation. |
| `Toolbar` | A group of controls with one Tab stop, and arrows that move focus between them. |
| `SpatialFocus` | Controls placed anywhere, such as cards on a board or tiles on a dashboard, with one Tab stop, where an arrow goes to the nearest one on screen in its direction. |
| `Slider` | A track with one or more thumbs. |
| `Splitter` | Panels in a row or a column, resized by a handle between each two, which can collapse a panel and restore it. |
| `RadioGroup` | Radios of which one at most is checked, behind one Tab stop, drawn as radios or as a segmented control. |
| `NumberInput` | A text field for one number, with step keys and two stepper buttons. |
| `Calendar` | A grid of days for each month shown, with one Tab stop and keys by day, week, month and year, that picks one date, several or a range between a min and a max, around unavailable days. |
| `Carousel` | Slides shown one page at a time, turned by a swipe, a wheel, Previous and Next, an indicator per page or the arrows, with only the page shown read to a screen reader. It can also turn by itself, and pauses for whoever is reading it. |
| `DatePicker` | A text field that reads a typed date, or two for a range's ends, beside a trigger that opens a calendar in a popover, with presets and Clear. |
| `OtpInput` | A one-time code drawn as slots over one text field, which takes typing, an input method, autofill and a pasted code, and is read as one field. |
| `PasswordInput` | A password field with a button that shows the password and keeps the caret, a warning while Caps Lock is on, and the hint that tells a password manager a current password from a new one. A shown password is shown to the eye only: a screen reader never reads it. |
| `DateInput`, `TimeInput` and `DateTimeInput` | A date, a time or both, typed in segments for the year, month, day, hour, minute, second and AM/PM, in any order, each a spin button, with a paste that fills them all. |
| `Form` and `Field` | A label, a hint and an error on any control, which reads them with its name, and a submit that shows the errors and goes to the first field in error. |
| `InlineEdit` | A value edited where it's shown, such as a title or a name in a list: Enter, F2, a double click or typing puts a text field in its place, and the app can refuse what it saves. |
| `Tree` | An outline of rows that expand and collapse, of any size, whose branches can load their children. |
| `Accordion` | Sections whose headers expand and collapse their panels, one or several at a time. One section is a collapsible. |
| `Grid` | A data grid of cells in rows, with one Tab stop, keys in two dimensions, a rectangle selection by the keys or a pointer drag, and copy, cut and paste as a spreadsheet reads them. |
| `Reorder` | A list or grid whose items a handle moves, by the keys or a pointer drag, with what a reader hears at each step. |
| `TreeReorder` | A tree whose items a handle moves before, after or into other items, by the keys or a pointer drag, within a maximum depth, with what a reader hears at each step. |
| `StickToBottom` | A log that follows new lines at its end until the reader scrolls up, with a button back to the end. |
| `Transfer` | Lists whose items a handle moves within and between them, alone or in a group, by the keys or a pointer drag, with lists that refuse an item and what a reader hears at each step. |
| `Move` | Items on a board that a pointer drag or Alt with the arrows moves in two dimensions, alone or in a group, with what a reader hears. |
| `Resize` | Boxes whose edges and corners a pointer drag or the arrows on a handle resize, within limits and an aspect ratio, with what a reader hears. |
| `Area` | A value in two dimensions that a press, a drag or the keys pick on a surface, such as a color's saturation and brightness, with a thumb that reads both. |
| `Lasso` | A surface where a pointer draws a rectangle that selects the items it touches, with Shift adding to the selection and what a reader hears. |
| `Connect` | Ports on a board, such as columns in a schema or nodes in a flow, that a pointer drag, a press on each or a press and the arrows join with a line, where the app says which joins it takes, with what a reader hears. |
| `Spans` | Ranges on tracks, such as bookings in a day's rooms or events in a week, that a pointer drag draws, moves and resizes, and the arrows move, with what a reader hears. |
| `Viewport` | A pane onto a canvas larger than itself, such as a whiteboard, that a drag, the wheel, two fingers and the keys pan and zoom, and that keyboard focus on an item brings into view. |

Popups nest and close in the right order, focus returns where it should, and every popup's state
lives in one `Overlays` per window.

There is no color picker widget. An app builds one from the widgets above and
`ui_behaviors::ColorPicker`, which holds the one color they edit, in HSV, HSL, sRGB or OKLCH. Its
`Color` reads CSS text, and says in words what a screen reader hears, such as "dark vivid blue":

| Part of the picker | Use |
| --- | --- |
| Saturation and brightness | `Area` |
| A hue, opacity or other channel's slider | `Slider` with one thumb |
| A channel's number | `NumberInput` |
| The color as text | Rune's `text_input`, read with `Color::parse` |
| Swatches | Rune's `radiogroup` with `no_focus_follows`, each named with `Color::describe` |

The docs of `ui_behaviors::color_picker` say what each part takes and how to keep the parts on one
color. The gallery's [color picker story](gallery/src/stories/color_picker.rs) is a whole one to
start from.

There is no image cropper widget either. An app builds one from `Resize` with
`Resize::move_handle`, which holds the crop as its one box, and `ui_behaviors::crop`, the pure math
that keeps the crop on the photo, in whole pixels, as people zoom, turn and flip it. The docs of
`ui_behaviors::crop` say how the two fit. The gallery's
[image cropper story](gallery/src/stories/image_cropper.rs) is a whole one to start from.

Group fields with `.role("group").label("Shipping address")` on the element around them, and
disable each field inside to disable the group.

## Controls Rune already has

This library doesn't repeat the controls that Rune's repository has in two other crates.
`rune-headless` leaves the look to the app, and `rune-kit` draws its controls with a theme. Neither
comes with `rune-ui-behaviors`. An app adds the one it needs from Rune's repository, at the same
revision as `rune`.

| For | Use |
| --- | --- |
| A checkbox | `rune_headless::Checkbox`, in a `FieldGroup` when there are several. For a "Select all" over them, keep a `CheckboxGroup` from `ui-behaviors`, which says whether the parent reads checked, mixed or unchecked and what a press on it does. |
| One toggle or a switch | `rune_headless::Toggle` or `Switch`. Enter flips a switch, so call `.press_on_return(false)` on it if Enter should submit your form instead, as on the web. |
| A group of toggles | `Toolbar`, above. Call `.checked(on)` on the look you return from `.row(..)`, as the example in its docs does. |
| A picture or a drawing that pans and zooms, with nothing in it to focus | `rune_headless::ZoomPan`. For a canvas of controls, use `Viewport`, above. |
| A photo that moves under a fixed frame, as for an avatar | `rune_headless::ZoomPan`, with `min_scale` in the `ZoomPanGeom` it measures set so the photo covers the frame. Read the crop with `to_content`. It doesn't move the photo by the arrows, so add them with `pan_by`. For a crop that moves over the photo, build an image cropper, above. |
| A wheel that scrolls to a value | `WheelPicker`, `DateWheel` or `TimeWheel` from `rune-kit`. To choose from a list without a wheel, use `Select` or a listbox. |
| A row that swipes to show its actions | `SwipeRow` from `rune-kit`. Only touch swipes it, so mount its `swipe_context_menu` for the mouse and the keyboard. The menu's keys need focus in the row, so call `.focusable(true)` on a row with nothing to focus. Or `rune_headless::swipe_row` for the gesture's state alone, which you feed from the row's `on_drag`. It has no keys, so put the same actions in a `ContextMenu` on the row. |
| A waterfall of requests or trace spans | `Tree`, above. Draw each row's bar with `time_axis` from `ui-behaviors`, and put the times in the row's label after its name. If a screen reader should read each column as a cell, use `Table` from `rune-kit` with `.row_nesting(..)`. Its arrows move by row too. |
| An event history or a list of steps | Elements of `rune` itself: role `list` with `.focus_group()`, role `listitem` with `.focusable(true)` on each event, and `.current(Current::Step)` on the current one. For tracks of ranges that a user edits, use `Spans`, above. |

## Status

- **Before 1.0.** The API can change between minor versions, and [cargo-semver-checks] decides
  each version's bump.
- **Rune.** Each release of `rune-ui-behaviors` pins a commit from Rune's `dev` branch.
- **Where it runs.** All the tests run on macOS on Apple Silicon, and CI runs them on Linux arm64.
  Windows is untested.
- **What the adapters don't say yet.** The pattern check reports the properties a pattern
  requires that the adapters don't expose. Today one is left, and it is unverified rather than
  known to be missing: whether a screen reader reads a tooltip once.
- **Oldest Rust.** `ui-behaviors` builds on Rust 1.88, and `rune-ui-behaviors` on 1.98, as Rune
  does.

## Using rune-ui-behaviors in your app

To use a [release](https://github.com/osmelmora/ui-behaviors/releases), replace `branch = "main"`
on the `rune-ui-behaviors` dependency below with `tag = "<release tag>"`. Copy the Rune revision
and patches from the README at that tag. Mixing revisions can give your app two incompatible
copies of Rune.

To follow `main`, use the dependencies below. Choose the Rune features your app needs.

```toml
[dependencies]
rune-ui-behaviors = { git = "https://github.com/osmelmora/ui-behaviors", branch = "main" }
rune = { git = "https://github.com/anomalyco/rune", rev = "04240250a2fbcfc7dcf17fbdb72e0d7737a1cb2c" }

# Rune's own patches, from the same revision. Cargo doesn't take patches from a dependency, so an
# app copies them into its workspace root's Cargo.toml.
[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "04240250a2fbcfc7dcf17fbdb72e0d7737a1cb2c" }
sctk-adwaita = { git = "https://github.com/anomalyco/rune", rev = "04240250a2fbcfc7dcf17fbdb72e0d7737a1cb2c" }
parley_engine = { git = "https://github.com/anomalyco/rune", rev = "04240250a2fbcfc7dcf17fbdb72e0d7737a1cb2c" }
wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "04240250a2fbcfc7dcf17fbdb72e0d7737a1cb2c" }
naga = { git = "https://github.com/anomalyco/rune", rev = "04240250a2fbcfc7dcf17fbdb72e0d7737a1cb2c" }
```

`rune_ui_behaviors::ui_behaviors` re-exports the state machines, so the app needs no second
dependency for them. On Linux, Rune loads the libraries its README lists under "Linux system
packages" when the app runs, such as `libxkbcommon0` and `libwayland-client0` on Debian and Ubuntu.

[`examples/consumer`](examples/consumer) is an app set up this way, in a workspace of its own. Its
test holds this section's revision and patches to the ones this repository builds with.

## An example

Tabs over an app's sections. The app owns its rows and the widget's state, and a lens tells the
widget where they are. The widget draws each tab with the app's own closure.

```rust
use rune_ui_behaviors::rune::{Cx, El, col, text};
use rune_ui_behaviors::ui_behaviors::{self, Item, LayoutDirection};
use rune_ui_behaviors::{Panel, Tabs, lens};

struct Section(&'static str);

impl Item for Section {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

struct App {
    sections: Vec<Section>,
    tabs: ui_behaviors::Tabs<&'static str>,
}

fn tabs() -> Tabs<App, Vec<Section>> {
    Tabs::new("sections", lens!(App => sections, tabs))
        .tab(|_, tab| text(tab.label.to_string()))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let parts = tabs().view(s, cx, "Settings", LayoutDirection::LeftToRight, |section| {
        Panel::Static(text(format!("{section} settings")))
    });
    col().child(parts.list).children(parts.panel)
}
```

This is the example `rune-ui-behaviors`' docs open with, where it runs as a test: Tab focuses the
first tab, and Right selects the next. Each widget's docs say what the app gives it and what it
gets back. Popups also need a `Layer` as the view's root and a `Window` polled from the app's
`poll`, as the crate docs explain.

## Checking your widgets

`rune_ui_behaviors::testing::check_pattern` runs a widget's WAI-ARIA pattern against a headless
runtime of your app. It presses keys and clicks as a user and assistive technology would,
and reads only Rune's accessibility tree, the way a screen reader does. The expected values come from your description
of the widget and from the pattern's rules, never from `ui-behaviors`, so the check doesn't share
the library's mistakes. It returns how many checks passed, or the step that failed with what it
expected and what it saw.

There is a check for each widget above. [`examples/consumer/tests/app.rs`](examples/consumer/tests/app.rs)
checks a settings screen's tabs this way.

## The gallery

```sh
cargo gallery
```

It opens Rune's Playground with a story for each widget and its variants, on macOS. A column
beside each story shows the pattern check's result and what a screen reader gets at each step of
the story's script. [`gallery/README.md`](gallery/README.md) has the stories and keys.

## Without Rune

`ui-behaviors` has no dependencies, so another toolkit can host it. The host turns its key events
into a `KeyPress`, hands it over with the rows as they are now, and carries out what comes back.
Its docs open with a listbox driven this way.

## Credits

The behavior follows the [WAI-ARIA Authoring Practices]. Where they leave a choice open, it mostly
follows the choices of [vercel-labs/ui], and its docs say where it differs. It is built on [Rune].

## Contributing and license

[`CONTRIBUTING.md`](CONTRIBUTING.md) explains the setup, the checks and how a change lands, and
[`SECURITY.md`](SECURITY.md) how to report a vulnerability. ui-behaviors is under the
[MIT license](LICENSE).

[WAI-ARIA Authoring Practices]: https://www.w3.org/WAI/ARIA/apg/patterns/
[Rune]: https://github.com/anomalyco/rune
[vercel-labs/ui]: https://github.com/vercel-labs/ui
[cargo-semver-checks]: https://github.com/obi1kenobi/cargo-semver-checks
