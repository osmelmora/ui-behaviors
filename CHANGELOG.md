# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.7.0](https://github.com/osmelmora/ui-behaviors/compare/v0.6.1...v0.7.0) - 2026-12-23

### Upgrading

This release moves Rune from `0424025` to `4013600`. In the same change, an app:

- moves its `rune` dependency to `rev = "40136003ab4c760e5d263c3012b86f27c5916b60"`.
- deletes Rune's entries from its `[patch.crates-io]` table. Rune needs none now.
- builds `rune-ui-behaviors` with Rust 1.99. `ui-behaviors` still builds on 1.88.
- turns on the Rune features it uses itself: text editing, text selection, virtual lists, headless runs and the Playground are now opt-in.
- uses `rune::rune_a11y` where it named Rune's `accesskit` types, and `rune::rune_json` where it named its `serde_json` ones.

Behavior an app may notice:

- Content the app raises inside a popup draws over popups opened later.
- A screen reader is offered a press on a carousel's disabled Previous or Next. It turns no page and stops the rotation.
- A number input's stepper held to the end of its range reads as disabled once it is released, not during the hold. `Pattern::NumberInput` expects that.

Rune's crates now declare the Open Font License 1.1 for the Inter and IBM Plex Mono fonts they bundle. An app that checks its dependencies' licences allows it for `rune-text-fonts`.

### Added

- *(number-input)* `NumberInput::pressed` says which stepper is held.

### Fixed

- The window can gain focus before the first poll, as it can for a story on Rune's Playground.
  Before, a story with a popup could panic there.

### Other

- *(deps)* [**breaking**] move Rune to 4013600 and drop its patches
- [**breaking**] raise `rune-ui-behaviors` to Rust 1.99, as Rune's manifests need

## [0.6.1](https://github.com/osmelmora/ui-behaviors/compare/v0.6.0...v0.6.1) - 2026-12-20

### Fixed

- *(testing)* `Pattern::PasswordInput` looks for a leaked password only where a reader hears or
  sees it: the texts a screen reader speaks or shows, and a range's value. It now fails an app
  that leaks a password holding `"` or `\`. It passes an app whose key, role or layout numbers
  hold the password's characters, such as a password of digits.

### Other

- *(password-input)* `PasswordInput::hide` also asks an app to hide the password when the window
  is hidden, which `Tx::window_visible` read in a poll says: a browser's Back hides the page and
  leaves the window active.

## [0.6.0](https://github.com/osmelmora/ui-behaviors/compare/v0.5.2...v0.6.0) - 2026-12-19

### Upgrading

Most of these breaks are new fields on the checkers' pattern structs. An app that builds one adds the field, usually set to `None`:

- `SliderPattern`: `thumbs_inside: false`, or `true` with `ThumbAlignment::Edge`.
- `GridPattern`: `copies: None`, `writes: None` and `editing: None`. `ExpectedCell` gains `read_only`, which `ExpectedCell::new` sets to `false`.
- `TriggerMenuPattern`: `tokens: None`. `Trigger` and `ExpectedTrigger` gain `max_visible: None`, or build with `..Trigger::new(text, items)`.
- `ComboboxPattern`: `free_text: None`.
- `ExpectedTransferItem`: `select_key: None`.

Other code changes:

- `Transfer::on_key` and `Transfer::drag_to` take one more argument, the group of a picked-up item: pass `|_| Vec::new()` for none. `Transfer::grab` takes the group as a slice: pass `&[]`.
- A popover host of the app's own, on the core, calls `Overlays::heard_tab_inside` when a popup's surface hears Tab or Shift-Tab that the host goes on to move focus for, before the next `poll`. Apps on `rune-ui-behaviors` change nothing.
- The core's `transfer::Message`, `transfer::Change` and `transfer::Moving` gain `count`, `moved` and `keys`. Code that builds one, or matches one without `..`, adds the field.
- `SubmenuPattern` or `MenubarPattern` with `rest: 0.3` changes it to `rest: 0.1`.

Behavior an app may notice:

- A popover or hover card stays open, with focus on itself, when its last control goes away.
- Submenus, the menubar and the navigation menu switch after 100 ms of rest instead of 300 ms, as vercel's do.
- In a grid with multiple selection, a finger moving sideways on a cell selects, and one moving up or down scrolls. A finger held on an enabled cell no longer opens a context menu around the grid, though a right click still does, and a drag from one no longer turns a carousel or other pager around it. `Pattern::Grid` now drags every rectangle grid.
- In a browser on a Mac, ⌘ is the main shortcut key for the grid, tree, virtual list, context menu, slider and splitter. Before, a web build took Control.

### Added

- *(testing)* [**breaking**] check a free-text combobox
- *(testing)* [**breaking**] check a grid's cell editing
- *(grid)* edit cells in place
- *(testing)* [**breaking**] check copies and writes on their own
- *(trigger-menu)* [**breaking**] cap the list
- *(trigger-menu)* [**breaking**] check tokens
- *(testing)* [**breaking**] check that a Transfer selection moves as one block
- *(transfer)* [**breaking**] move a selected group of items as one block
- *(trigger-menu)* say tokens as they come and go
- *(trigger-menu)* keep tokens whole beside triggers
- *(testing)* [**breaking**] check a grid's clipboard
- *(grid)* copy, cut, paste and clear cells
- *(slider)* [**breaking**] thumbs that stay inside the track
- *(splitter)* a double-click puts a handle back where the layout started
- *(resize)* a Move handle that moves a box by keyboard
- *(resize)* Home, End and the Page keys on an edge handle
- *(testing)* check a grid's drag selection
- *(grid)* select cells by dragging
- *(combobox)* let the text be the value
- *(grid)* step the active cell one cell from a cell
- *(crop)* crop math for an image cropper built from Resize
- *(grid)* say which cells a copy takes and where a paste lands
- read and write cells as tab-separated text
- *(grid)* keep whether a pointer drag is selecting
- *(grid)* select from one cell to another by key

### Fixed

- *(testing)* [**breaking**] check every value a free-text app hears in a step
- *(testing)* read the highlight before Enter on free text that spells a label
- *(testing)* [**breaking**] compare the text a free-text combobox submits
- *(combobox)* tell on_change the user's edit, not on_query_change's value
- *(grid)* clear a cut's cells only when no edit started or saved meanwhile
- *(testing)* time a navigation menu's crossing just short of its 100 ms rest
- *(popover)* send Tab from a popover resting on itself past its trigger
- *(popover)* close it for a Tab Rune replays after a key sequence runs out
- *(popover)* keep it open when the app's surface takes the Tab that removes its last control
- *(testing)* catch edits that wrap or reach later read-only cells
- *(testing)* stop rejecting correct grids in the edit check
- *(grid)* read a cell the editor refuses as read-only
- *(grid)* hold an edit to the grid's rules while it lasts
- *(grid)* cancel an edit whose cell is gone
- *(grid)* drop a paste the clipboard answers after an edit
- *(navigation-menu)* give a stopped crossing up after 100 ms
- *(menu)* [**breaking**] give a stopped crossing up after 100 ms
- *(popover)* [**breaking**] keep a popover or hover card open when its last control leaves
- *(testing)* hear every token announcement, and take empty words as silence
- *(trigger-menu)* say a choice's tokens once and a loaded draft's never
- *(trigger-menu)* keep a write within the text and a token within the length limit
- *(trigger-menu)* end every query at a token
- *(testing)* press Delete on a read-only cell in a grid's check
- *(grid)* select nothing after a paste whose write moves the cells
- *(grid)* clear a cut's cells only once the clipboard holds them
- *(testing)* check a Transfer selection by a drag and beside a lone pickup
- *(grid)* leave group headers and separators out of a cut and a clear
- *(keys)* read the primary modifier from the runtime's key platform
- *(splitter)* check a reset by the panels before the handle, and say it can pass its start
- *(slider)* edge thumbs map presses by the drawn track under scaling
- *(resize)* a disabled box and an overflowing Page key keep the size keys
- *(grid)* follow the cell drawn under a drag, and start each press afresh
- *(combobox)* take a held Enter's repeats in free text
- *(combobox)* submit the text while new suggestions load
- *(trigger-menu)* list no stray rows under a cap, and press only a listed item
- *(crop)* whole pixels for the least size, the ratio and a crop's place
- *(transfer)* never say or commit a place the next rebase undoes
- *(grid)* measure a paste's width by the rows that fit
- *(tsv)* keep a quoted empty cell at the end of the text

### Other

- Merge remote-tracking branch 'origin/main' into feat/combobox-free-text
- *(combobox)* list how vercel's inline completion highlights
- *(combobox)* say the submitOnSelect recipe submits only on a change
- Merge pull request #104 from osmelmora/feat/grid-edit
- Merge remote-tracking branch 'origin/main' into feat/grid-edit
- *(combobox)* document a free-text combobox as Autocomplete
- *(combobox)* pin a free-text combobox in an app
- *(grid)* draw the cells through the grid as it hosts the editor
- Merge remote-tracking branch 'origin/main' into fix/popover-and-rest-time
- *(popover)* say where a popover whose last control leaves still closes
- *(testing)* fail the edit check on three more faults
- Merge remote-tracking branch 'origin/main' into feat/grid-clipboard
- Merge pull request #99 from osmelmora/feat/trigger-menu-tokens
- Merge pull request #98 from osmelmora/feat/transfer-groups
- Merge pull request #97 from osmelmora/feat/grid-drag-select
- Merge remote-tracking branch 'origin/main' into feat/trigger-menu-tokens
- Merge remote-tracking branch 'origin/main' into feat/transfer-groups
- Merge remote-tracking branch 'origin/main' into feat/grid-drag-select
- Merge remote-tracking branch 'origin/main' into feat/widget-keys
- *(grid)* wrap the clipboard docs at 100 columns
- *(grid)* say that a pending paste writes through the key press's on_write
- *(transfer)* start the fixture with a card checked, not set it after
- Merge remote-tracking branch 'origin/main' into feat/grid-drag-select
- *(grid)* pin what a drag over the cells needs from Rune
- Merge pull request #102 from osmelmora/feat/grid-clipboard
- Merge pull request #100 from osmelmora/feat/crop
- Merge remote-tracking branch 'origin/main' into feat/crop
- *(trigger-menu)* build the cap's kept rows with an iterator
- *(crop)* group a float's digits as clippy asks

## [0.5.2](https://github.com/osmelmora/ui-behaviors/compare/v0.5.1...v0.5.2) - 2026-12-19

### Changed

- *(testing)* `Pattern::Reorder`, `Pattern::TreeReorder` and `Pattern::Transfer` now check that an
  item picked up with the keyboard goes back down when focus leaves it. The adapters do this. An
  app that drives `Reorder`, `TreeReorder` or `Transfer` from its own view calls their new
  `focus_left` when focus leaves the held item, or its check fails.

### Added

- *(testing)* check a board of ports with ConnectPattern
- *(connect)* add the Rune adapter for ports on a board
- *(testing)* check a carousel that turns by itself
- *(carousel)* turn the carousel by itself in Rune
- *(testing)* check paginations with Pattern::Pagination
- *(pagination)* add the Pagination adapter for Rune
- *(testing)* check password inputs with Pattern::PasswordInput
- *(password)* show a password and warn of Caps Lock
- *(testing)* check a spatial focus group
- *(spatial)* bind spatial focus to Rune
- *(drag)* scroll an item that a key moves into view
- *(testing)* check a date or a time typed in segments
- *(segments-input)* add DateInput, TimeInput and DateTimeInput
- *(testing)* check a pane that pans and zooms a canvas
- *(viewport)* add a pane that pans and zooms a canvas
- *(testing)* check carousels with Pattern::Carousel
- *(carousel)* bind the carousel to Rune's scroll snapping
- *(testing)* check a drag held near a scroll area's edge
- *(drag)* follow the content an edge scroll moves under a held drag
- *(testing)* check values edited in place
- *(inline-edit)* add the InlineEdit adapter for Rune
- *(testing)* check a form's fields with Pattern::Field
- *(field)* put a label, a hint and an error on any control
- *(otp)* let the app describe the OtpInput's text field
- *(connect)* add the core of joining two ports
- *(carousel)* turn a carousel by itself
- *(pagination)* work out which pages to show
- *(spatial)* find the nearest item on screen in an arrow's direction
- *(time-axis)* place spans of time on an axis with round ticks
- *(carousel)* add the paging core
- *(viewport)* add the math of a canvas that pans and zooms
- *(inline-edit)* add an inline editing model
- *(form)* decide when a form's errors show
- *(checkbox)* work out a "select all" checkbox
- *(color-picker)* keep one color that every part of a picker edits
- *(color)* read, convert, fit and describe colors
- *(segments)* add date and time fields typed in segments
- *(time)* add a time of day and a date with a time

### Fixed

- *(testing)* check which ports a connection joins, and every arrow's words
- *(connect)* check ports against the last frame, and drag in window points
- *(testing)* enter a rotating carousel with Tab and hold it from the slides
- *(carousel)* hold the rotation until half of the viewport's own area shows
- *(pagination)* make a gap inert
- *(pagination)* keep focus in the list when its page goes away
- *(testing)* fail a pagination that reads two current pages
- *(testing)* check focus after assistive technology's Click
- *(testing)* let the pagination check go back through First or Last
- *(testing)* check Shift with every arrow, and an item taller than its view
- *(spatial)* keep the group reachable by Tab while its stop isn't drawn
- *(password)* take the Caps Lock warning away with the window's focus
- *(tree-reorder)* keep depth_range's bounds in order, and hold back one press only
- *(drag)* keep the item under the pointer when a zoom and a move share a frame
- *(drag)* keep a move or a resize under the pointer through a zoom
- *(reorder)* put a held item back when focus leaves it
- *(testing)* work out a day's largest number from its month and year
- *(segments-input)* keep focus, drops and read-only segments in order
- *(testing)* tell that a command ran when it also ran last
- *(testing)* expect focus on a held date only in a month shown
- *(testing)* press a toast where no button is
- *(testing)* tell a scroll from a row that grows as it is highlighted
- *(trigger-menu)* reveal a row the keyboard takes over
- *(tree-reorder)* keep every other row under its parent
- *(testing)* check that Tab reaches a viewport and no clip hides its item
- *(viewport)* let a pan after a focus win over the second reveal
- *(testing)* rest the edge scroll check away from its press
- *(drag)* keep the drag origin in place right to left
- *(carousel)* rest where the alignment says and take only its own wheels
- *(testing)* look for a carousel's slides inside it, and by what they are
- *(testing)* hear what Pattern::Field's form announces
- *(field)* read a group's error, scroll to the field, and tell siblings apart
- *(date-picker)* mark a value that can't be picked
- *(command)* run a shortcut made of Enter from the field
- *(toast)* let timers run after a click
- *(testing)* check the selection across lines and allow a value's own actions
- *(inline-edit)* keep a composition, a moved input and a listener's focus return
- *(trigger-menu)* hold a modified Enter and the scroll
- *(connect)* keep a drag's pointer, and an ignored start's line
- *(carousel)* ignore a zero interval and keep the pauses on a new one
- *(spatial)* take a rect that isn't finite for no place, on every step
- *(time-axis)* end the search for a tick in a very short range
- *(reorder)* let a host say focus left the item the keys hold
- *(overlay)* stop Escape at a modal that closes from inside
- *(color)* give black and white no chroma, and keep a gesture through set_space
- *(overlay)* pass Escape by a non-modal drawer
- *(segments)* keep the date on a pasted time and read AM or PM in a commit

### Other

- Merge remote-tracking branch 'origin/main' into feat/connect
- *(connect)* say where on_connect takes the time from
- say why a disabled button keeps its press handler
- Merge remote-tracking branch 'origin/main' into feat/carousel-rotation
- *(carousel)* wrap the rotation facts' header
- *(carousel)* a viewport too tall to turn is more than twice the window
- Merge remote-tracking branch 'origin/main' into feat/pagination
- Merge pull request #91 from osmelmora/feat/password-input
- *(testing)* prove the rotating check fails on focus lost and a short interval
- *(carousel)* pin what a rotating carousel needs of Rune
- Merge remote-tracking branch 'origin/main' into feat/password-input
- *(field)* count the password field in the form's field list
- Merge remote-tracking branch 'origin/main' into feat/spatial-focus
- Merge remote-tracking branch 'origin/main' into fix/held-items
- Merge pull request #88 from osmelmora/feat/viewport
- Merge remote-tracking branch 'origin/main' into feat/password-input
- Merge pull request #87 from osmelmora/feat/segments-input
- Merge remote-tracking branch 'origin/main' into fix/held-items
- Merge remote-tracking branch 'origin/main' into feat/viewport
- *(viewport)* drop the limit on a zoom during a drag
- Merge remote-tracking branch 'origin/main' into feat/spatial-focus
- Merge remote-tracking branch 'origin/main' into feat/segments-input
- *(field)* say how to put a date or a time input in a field
- *(spatial)* name where focus goes when its card is removed
- *(viewport)* say what a pan, a zoom and the pane's edge do to a drag
- Merge remote-tracking branch 'origin/main' into fix/upstream-catchup
- Merge remote-tracking branch 'origin/main' into fix/upstream-catchup
- Merge remote-tracking branch 'origin/main' into feat/segments-input
- Merge remote-tracking branch 'origin/main' into feat/color-picker
- Merge remote-tracking branch 'origin/main' into feat/viewport
- Merge remote-tracking branch 'origin/main' into feat/drag-auto-scroll
- *(drag)* say what a wheel does and when vercel's drags scroll
- *(segments-input)* pin what Rune does with a field that is a segment
- Merge remote-tracking branch 'origin/main' into feat/color-picker
- Merge remote-tracking branch 'origin/main' into feat/viewport
- Merge remote-tracking branch 'origin/main' into feat/carousel
- Merge remote-tracking branch 'origin/main' into fix/upstream-catchup
- Merge remote-tracking branch 'origin/main' into feat/field
- Merge remote-tracking branch 'origin/main' into feat/viewport
- Merge remote-tracking branch 'origin/main' into feat/field
- *(otp)* say what OtpInput::field's closure returns
- *(color-picker)* say which widget makes each part of a picker
- *(color-picker)* pin what Rune does under a picker's parts
- Merge branch 'main' into feat/carousel
- Merge remote-tracking branch 'origin/main' into feat/drag-auto-scroll
- Merge remote-tracking branch 'origin/main' into feat/inline-edit
- *(carousel)* pin the Rune scrolling facts a carousel rests on
- say what a swipe row and a locked toggle need
- *(field)* pin the Rune facts a field rests on
- *(toolbar)* show a group of toggles
- *(popover)* say to keep one Tab stop as the content changes
- *(pagination)* say how many items PageRange::items allocates
- Merge pull request #85 from osmelmora/feat/time-axis
- Merge remote-tracking branch 'origin/main' into feat/time-axis
- *(toolbar)* move the one Tab stop into roving
- *(gallery)* a screen reader's step takes the typed color first
- *(carousel)* say that the slides to a page are fixed
- Merge pull request #79 from osmelmora/feat/checkbox-group
- Merge remote-tracking branch 'origin/main' into feat/field

## [0.5.1](https://github.com/osmelmora/ui-behaviors/compare/v0.5.0...v0.5.1) - 2026-12-14

### Added

- *(dialog)* restore focus for dialogs opened without a trigger

## [0.5.0](https://github.com/osmelmora/ui-behaviors/compare/v0.4.2...v0.5.0) - 2026-12-12

### Other

- *(deps)* [**breaking**] move Rune to 0424025

## [0.4.2](https://github.com/osmelmora/ui-behaviors/compare/v0.4.1...v0.4.2) - 2026-12-12

### Added

- *(testing)* check date pickers with Pattern::DatePicker
- *(date-picker)* bind the DatePicker to Rune
- *(calendar)* hear a completed pick, and reset focus to the tab stop
- *(popover)* open focus on a target the app names, and name the dialog
- *(testing)* check calendars with Pattern::Calendar
- *(calendar)* bind the calendar to Rune with real roving focus on its days
- *(otp)* add the OtpInput adapter for Rune
- *(date-picker)* commit typed dates into a calendar's value
- *(date)* read and write dates typed in numbers
- *(calendar)* add a calendar of month grids with roving focus and three selection modes
- *(otp)* add a one-time code model

### Fixed

- *(testing)* pick from today and check a pointer pick in DatePickerPattern
- *(date-picker)* show Clear in the app's words
- *(date-picker)* press Clear and presets on Return
- *(calendar)* land a turned page at once
- *(calendar)* read edge days and disabled buttons as their presses act
- *(date-picker)* show a reversed range's first date
- *(date-picker)* drop text left behind for good

### Other

- *(date-picker)* name Clear's look type for clippy
- *(date-picker)* add the DatePicker story, README rows and vercel differences
- *(date-picker)* pin the Rune facts the date picker rests on
- Merge branch 'main' into feat/date-picker
- Merge branch 'main' into feat/otp-input
- *(otp)* check OtpInput against vercel's OTP input rules
- *(otp)* pin the Rune text-field facts OtpInput relies on
- *(calendar)* pin what Rune does with a calendar's days
- point lists of rows with their own heights at Rune's virtual rows
- build each crate's integration tests as one binary

## [0.4.1](https://github.com/osmelmora/ui-behaviors/compare/v0.4.0...v0.4.1) - 2026-12-10

### Added

- *(testing)* assert the current page and the area's role description
- *(navigation-menu)* mark the current page's link
- *(area)* say the thumb is a "2D slider"
- *(date)* add a pure date module for calendars and pickers

## [0.4.0](https://github.com/osmelmora/ui-behaviors/compare/v0.3.2...v0.4.0) - 2026-12-10

### Added

- *(overlay)* keep a host's poll mark, and say when a poll asked to tab on
- *(testing)* check a trigger menu against vercel's specs and the APG
- *(trigger-menu)* add a Rune adapter for suggestions at the caret of a text field
- *(trigger-menu)* add a machine for suggestions after a trigger at the caret

### Other

- *(deps)* [**breaking**] move Rune to beb1ab7
- *(deny)* drop the spellbook exception Rune no longer brings
- name the libraries Rune loads on Linux
- say the adapters leave out the current page and role descriptions
- Merge remote-tracking branch 'origin/main' into feat/wave-5-trigger-menu

## [0.3.2](https://github.com/osmelmora/ui-behaviors/compare/v0.3.1...v0.3.2) - 2026-12-10

### Added

- *(spans)* add the spans pattern checker
- *(spans)* add the Rune spans adapter
- *(testing)* check a lasso surface against vercel's rectangle selection
- *(lasso)* add a Rune adapter that selects the items a drawn rectangle touches
- *(testing)* check areas against vercel's area specs
- *(area)* add a Rune adapter for a value picked on a surface
- *(testing)* check resizable boxes against vercel's resize specs
- *(resize)* add a Rune adapter for boxes resized by their edges and corners
- *(spans)* add the pure spans machine
- *(lasso)* add a machine that selects the items a drawn rectangle touches
- *(area)* add a pure machine for a value picked on a surface
- *(resize)* add a pure machine for resizing boxes by their edges and corners

### Other

- Merge remote-tracking branch 'origin/main' into feat/wave-5-spans
- *(testing)* give the lasso pattern vercel's overlap rule
- Merge remote-tracking branch 'origin/main' into feat/wave-5-lasso
- Merge remote-tracking branch 'origin/main' into feat/wave-5-resize

## [0.3.1](https://github.com/osmelmora/ui-behaviors/compare/v0.3.0...v0.3.1) - 2026-12-06

### Added

- *(testing)* check a board of movable items against vercel's move specs
- *(move)* add a Rune adapter for boards of movable items
- *(transfer)* add the Rune adapter for moving items between lists
- *(testing)* check a reorderable tree against vercel's tree reorder specs
- *(tree-reorder)* add a Rune adapter for reorderable trees
- *(testing)* check a log that sticks to its bottom
- *(stick-to-bottom)* bind the log to Rune
- *(testing)* check a reorderable list against vercel's reorder specs
- *(reorder)* add a Rune adapter for reorderable lists
- *(move)* add a machine that moves items in two dimensions
- *(transfer)* move items between lists by keyboard and pointer
- *(tree-reorder)* add a pure tree reorder machine
- *(reorder)* add a pure reorder machine for lists and grids
- *(stick-to-bottom)* add the scroll-follow state machine

### Fixed

- *(tree-reorder)* run the view twice for a press, as Reorder does
- *(transfer)* land one-frame drags in a flipped popover
- *(tree-reorder)* measure at the press so a one-frame drag lands
- *(reorder)* measure at the press so a one-frame drag lands
- *(reorder)* keep a rebase the view draws
- *(stick-to-bottom)* keep the log's state Send and Sync
- *(stick-to-bottom)* judge a key only in the frame it arrived in
- *(reorder)* let a host keep a rebase with Reorder::rebase

### Other

- Merge remote-tracking branch 'origin/main' into fix/reorder-rebase-and-press-rects
- Merge remote-tracking branch 'origin/main' into feat/wave-5-move
- Merge remote-tracking branch 'origin/main' into feat/wave-5-transfer
- *(transfer)* check lists of moving items against vercel's transfer
- Merge remote-tracking branch 'origin/main' into feat/wave-5-tree-reorder
- Merge remote-tracking branch 'origin/main' into feat/wave-5-stick-to-bottom

## [0.3.0](https://github.com/osmelmora/ui-behaviors/compare/v0.2.0...v0.3.0) - 2026-12-05

### Added

- *(testing)* check a navigation menu against vercel's navigation menu specs
- *(navigation-menu)* add a Rune navigation menu
- *(testing)* check a command list and its palette against vercel's command specs
- *(command)* add a Rune command list and a palette a window shortcut opens
- *(testing)* check a menubar against the APG menubar pattern
- *(menubar)* add the Rune menubar adapter
- *(menubar)* add a menubar machine over the menu tree
- *(testing)* check a drawer against vercel's drawer specs
- *(drawer)* add a Rune drawer built on the dialog
- *(testing)* [**breaking**] check a multiple combobox and its chips against the combobox pattern
- *(combobox)* draw a multiple combobox's values as chips in the Rune adapter
- *(testing)* check a hover card against vercel's hover card specs
- *(hover_card)* add a Rune hover card
- *(toast)* add a toast story to the gallery
- *(testing)* check a toaster against vercel's toast behavior
- *(toast)* add a Rune toaster mounted as a raised region of the window
- *(combobox)* hold any number of values, with keys for their chips
- *(testing)* check a combobox whose options load against the combobox pattern
- *(testing)* [**breaking**] check a multiple select against the select pattern
- *(combobox)* show and say the loading, empty and error states of loaded options
- *(combobox)* hand each option's matched text to the kit
- *(combobox)* [**breaking**] rank fuzzy matches within their groups and mark matched text
- *(select)* show a multiple select's values in the Rune adapter
- *(grid)* check a grid against the WAI-ARIA grid pattern
- *(grid)* add the Rune grid adapter with its facts and usage tests
- *(testing)* [**breaking**] check group headers, separators and option places
- *(listbox)* read group headers and separators in every list adapter
- *(number_input)* check a number input against the spinbutton pattern
- *(number_input)* bind the number input to Rune
- *(tree)* draw and announce tree checkboxes in the Rune adapter
- *(radio)* add the APG radio group checker
- *(radio)* add the Rune RadioGroup adapter
- *(toolbar)* check a toolbar against the APG toolbar pattern
- *(toolbar)* bind the toolbar to Rune
- *(testing)* check the accordion and disclosure patterns
- *(accordion)* bind the accordion to Rune
- *(splitter)* check the window splitter pattern
- *(splitter)* bind the splitter to Rune
- *(collection)* say what kind of row a collection row is
- *(geometry)* [**breaking**] add f64 geometry and DragSession, migrate safe_area and slider
- *(combobox)* [**breaking**] replace Field::caret_at_end with byte caret offset
- *(navigation-menu)* add a pure navigation menu run by the window's overlays
- *(command)* add a pure command list with pages, pending commands and announcements
- *(drawer)* add a pure drawer that rests on snap points and follows a drag
- *(hover_card)* run hover cards in the window's overlays
- *(toast)* add a pure toaster with timers, pauses and announcements
- *(async_options)* load a list's options for the typed text
- *(select)* hold any number of values with Select::multiple
- *(grid)* add a grid with 2D focus and a rectangle selection
- *(selection)* read a rectangle's columns and rows
- *(combobox)* list group headers and separators by vercel's data rule
- *(number_input)* add the number input's pure machine
- *(tree)* [**breaking**] add tri-state checkboxes over the outline
- *(radio)* add RadioGroup, the APG radio group as a pure machine
- *(toolbar)* add the pure toolbar machine
- *(combobox)* add Filter::Fuzzy, which ranks options by fuzzy score
- *(fuzzy)* add fuzzy scoring and match ranges
- *(accordion)* add the accordion machine
- *(splitter)* add the splitter machine for resizable panels
- *(selection)* add Coverage and scoped select-all and toggle-all
- *(selection)* add Rectangular for ranges over a grid's cells
- *(selection)* add OutlineOrder for ranges over an outline
- *(selection)* make Selection and Cursor public
- *(number)* add an exact decimal grid, number text and key moves
- *(input_history)* add shell-style input history for text fields
- *(undo)* add UndoStack, an undo and redo history with grouped edits
- *(drag)* mint DragId from the process-wide token counter

### Fixed

- *(command)* keep the dialog's return plan on the trigger's static key
- *(testing)* hold an async combobox's replaced load to what it listed
- *(testing)* let a heading whose option is the pinned highlight head others
- *(select)* keep focus on an open select's option as it changes group
- *(testing)* [**breaking**] tell groups apart by place and expect no header in a ranked list
- *(listbox)* keep focus across a regroup and read no empty group
- *(testing)* read a grid's cells inside that grid only
- *(grid)* keep a range whose corner cell stops being selectable
- *(combobox)* complete nothing when the typed text spells an option
- *(number)* read a grid's own values back as their ticks

### Other

- *(layer)* say what mounting every popup raised gives up
- Merge remote-tracking branch 'origin/main' into feat/wave-4-navigation-menu
- Merge remote-tracking branch 'origin/main' into feat/wave-4-command
- *(command)* name the cost of each Rune command call
- Merge remote-tracking branch 'origin/main' into feat/wave-4-menubar
- Merge remote-tracking branch 'origin/main' into feat/wave-4-drawer
- *(drawer)* name two more differences from vercel
- Merge remote-tracking branch 'origin/main' into feat/wave-3-combobox-chips
- *(combobox)* say where the Rune chips differ from vercel's
- Merge remote-tracking branch 'origin/main' into feat/wave-4-hover-card
- Merge remote-tracking branch 'origin/main' into feat/wave-4-toaster
- Merge remote-tracking branch 'origin/main' into feat/wave-3-async-options
- *(async_options)* say what each call drops and where the messages differ from vercel
- Merge remote-tracking branch 'origin/main' into feat/wave-3-multiple-select
- Merge remote-tracking branch 'origin/main' into feat/wave-3-groups
- *(listbox)* point the group headers section at the group builders
- Merge remote-tracking branch 'origin/main' into feat/wave-3-grid
- *(grid)* say Meta+A passes off macOS
- Merge remote-tracking branch 'origin/main' into feat/wave-3-grid
- Merge remote-tracking branch 'origin/main' into feat/wave-2-number-input
- Merge remote-tracking branch 'origin/main' into feat/wave-2-radio
- Merge remote-tracking branch 'origin/main' into feat/wave-2-toolbar
- Merge remote-tracking branch 'origin/main' into feat/wave-2-accordion
- Merge remote-tracking branch 'origin/main' into feat/wave-3-groups
- Merge pull request #28 from osmelmora/feat/wave-2-tree-checkboxes
- Merge remote-tracking branch 'origin/main' into feat/wave-2-radio
- Merge remote-tracking branch 'origin/main' into feat/wave-2-accordion
- Merge remote-tracking branch 'origin/main' into feat/wave-2-toolbar
- Merge pull request #19 from osmelmora/feat/wave-1-nav-kind
- *(tree)* check tree checkboxes against the pattern
- Merge pull request #14 from osmelmora/feat/wave-1-geometry-and-drag
- *(combobox)* name the rows that wait for the next listed option
- Merge pull request #20 from osmelmora/feat/wave-2-number
- Merge pull request #23 from osmelmora/feat/wave-2-fuzzy
- Merge pull request #21 from osmelmora/feat/wave-1-selection-cursor
- Merge remote-tracking branch 'origin/main' into feat/wave-2-number
- Merge pull request #22 from osmelmora/feat/wave-2-splitter
- Merge pull request #18 from osmelmora/feat/wave-2-input-history
- Merge pull request #17 from osmelmora/feat/wave-2-undo
- *(selection)* add the rows in place on an additive select-all
- *(selection)* shrink the stored keys once most are removed
- *(slider)* step through number::Grid and its key map
- *(nav)* [**breaking**] land every highlight move in one private nav module

## [0.2.0](https://github.com/osmelmora/ui-behaviors/compare/v0.1.1...v0.2.0) - 2026-11-29

### Added

- *(input)* [**breaking**] add KeyRelease, secondary modifier, new keys, and slider key-up commits

### Fixed

- *(rune-ui-behaviors)* use platform primary modifier in tree tests

## [0.1.1](https://github.com/osmelmora/ui-behaviors/compare/v0.1.0...v0.1.1) - 2026-11-29

### Other

- *(rune-ui-behaviors)* pin Rune input, drag-repeat, and modal facts

## [0.1.0](https://github.com/osmelmora/ui-behaviors/releases/tag/v0.1.0) - 2026-11-29

### Added

- re-export rune and ui_behaviors, and open the docs with examples

### Other

- make TreeState and VirtualState read-only and add VirtualListbox::apply
- check licences, sources and advisories with cargo-deny
- keep the listbox's Input and Outcome in its module
- rename ValueRef::to_owned to to_value
- document every public item
- name the oldest Rust each crate builds on
- mark the types that can grow non_exhaustive
- license the workspace under MIT
- Rename the crates to ui-behaviors and rune-ui-behaviors
