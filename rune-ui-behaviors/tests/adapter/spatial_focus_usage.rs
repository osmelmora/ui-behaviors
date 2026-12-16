use crate::common;

use common::drive::{FRAME, focus, focused, node, plain, rect, settle};
use rune::{
    Cx, El, Env, GrowthSpec, Key, KeyEvent, Mods, Runtime, ScrollSpec, TextEdit, TextStyle, Tx,
    col, el, row, text_input,
};
use rune_ui_behaviors::{SpatialFocus, lens};
use ui_behaviors::{Item, RowKind};

const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

struct Note {
    name: &'static str,
    at: (f32, f32),
    enabled: bool,
    kind: RowKind,
}

impl Item for Note {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

struct App {
    notes: Vec<Note>,
    focus: ui_behaviors::SpatialFocus<&'static str>,
    field: TextEdit,
    steps: i32,
    opened: Vec<&'static str>,
    keys: Vec<Key>,
    default_presses: usize,
    in_second_column: Option<&'static str>,
}

fn notes() -> SpatialFocus<App, Vec<Note>> {
    SpatialFocus::new("notes", lens!(App => notes, focus))
}

/// The places vercel's end-to-end test gives its notes, as parts of a 500 by 400 board.
const NOTES: [(&str, (f32, f32)); 5] = [
    ("Call Hollis", (40.0, 48.0)),
    ("Ship docs", (310.0, 24.0)),
    ("Lunch", (180.0, 176.0)),
    ("Review", (20.0, 280.0)),
    ("Gym", (350.0, 256.0)),
];

fn app(notes: impl IntoIterator<Item = (&'static str, (f32, f32))>) -> App {
    App {
        notes: notes
            .into_iter()
            .map(|(name, at)| Note {
                name,
                at,
                enabled: true,
                kind: RowKind::Choice,
            })
            .collect(),
        focus: ui_behaviors::SpatialFocus::new(),
        field: TextEdit::default(),
        steps: 0,
        opened: Vec::new(),
        keys: Vec::new(),
        default_presses: 0,
        in_second_column: None,
    }
}

fn run(app: App, view: fn(&App, &mut Cx<App>) -> El) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (640.0, 480.0), Env::default());
    rt.frame(0.0);
    rt
}

fn look(name: &'static str) -> El {
    el().size(90.0, 40.0).role("button").label(name)
}

fn card(name: &'static str) -> El {
    look(name)
        .press_on_return()
        .on_press(move |s: &mut App| s.opened.push(name))
}

fn page(group: El) -> El {
    col()
        .child(group)
        .child(
            el().key("default")
                .role("button")
                .label("Default")
                .size(60.0, 24.0)
                .default_button()
                .on_press(|s: &mut App| s.default_presses += 1),
        )
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            s.keys.push(ev.key.clone());
            false
        })
}

/// Cards where the app puts them, which Alt with an arrow nudges by half a board.
fn board(s: &App, cx: &mut Cx<App>) -> El {
    let cards = s.notes.iter().map(|note| {
        let name = note.name;
        let nudge = move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if !ev.mods.alt || ev.key != Key::Right {
                return false;
            }
            if let Some(note) = s.notes.iter_mut().find(|n| n.name == name) {
                note.at.0 += 250.0;
                tx.instant();
            }
            true
        };
        let card = match note.enabled {
            true => card(name),
            false => look(name),
        };
        let card = card.absolute(note.at.0, note.at.1).on_key(nudge);
        notes().item(s, &note.name, card)
    });
    page(notes().group(cx, "Notes", el().size(500.0, 400.0).children(cards)))
}

fn press(rt: &mut Runtime<App>, key: Key) -> String {
    plain(rt, key);
    let on = focused(rt);
    let on = on.strip_prefix("notes/row/").unwrap_or(&on);
    on.trim_end_matches("(ring)").to_owned()
}

#[test]
fn arrows_go_to_the_nearest_note_on_screen() {
    let mut rt = run(app(NOTES), board);
    focus(&mut rt, "notes/row/Call Hollis");
    assert_eq!(press(&mut rt, Key::Down), "Review");
    assert_eq!(press(&mut rt, Key::Right), "Lunch");
    assert_eq!(press(&mut rt, Key::Right), "Gym");
    assert_eq!(press(&mut rt, Key::Up), "Ship docs");
}

#[test]
fn two_arrows_in_one_frame_move_twice() {
    let mut rt = run(app(NOTES), board);
    focus(&mut rt, "notes/row/Call Hollis");
    for key in [Key::Down, Key::Right] {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
    }
    settle(&mut rt);
    assert_eq!(focused(&rt), "notes/row/Lunch(ring)");
}

#[test]
fn the_app_s_own_key_on_a_card_runs_first_and_the_next_arrow_reads_the_card_s_new_place() {
    let mut rt = run(app(NOTES), board);
    focus(&mut rt, "notes/row/Call Hollis");
    common::drive::key(&mut rt, Key::Right, ALT);
    assert_eq!(focused(&rt), "notes/row/Call Hollis(ring)");
    assert_eq!(rect(&rt, "notes/row/Call Hollis")[0], 290.0);
    assert_eq!(press(&mut rt, Key::Down), "Gym", "Review before the nudge");
}

#[test]
fn enter_opens_the_app_s_card_and_on_a_disabled_one_goes_on_to_the_default_button() {
    let mut s = app(NOTES);
    s.notes[3].enabled = false;
    let mut rt = run(s, board);
    focus(&mut rt, "notes/row/Call Hollis");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.opened, ["Call Hollis"]);
    assert_eq!(rt.state.default_presses, 0);
    assert_eq!(press(&mut rt, Key::Down), "Review");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.opened, ["Call Hollis"]);
    assert_eq!(rt.state.default_presses, 1);
}

#[test]
fn a_reader_hears_the_group_with_the_app_s_hint_and_each_card_as_the_app_s_button() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let cards = (s.notes.iter()).map(|note| notes().item(s, &note.name, card(note.name)));
        notes()
            .group(cx, "Notes", row().children(cards))
            .description("Arrow keys move between notes.")
    }
    let rt = run(app(NOTES), view);
    let group = node(&rt, "notes");
    assert_eq!(
        (&group["role"], &group["name"], &group["description"]),
        (
            &"group".into(),
            &"Notes".into(),
            &"Arrow keys move between notes.".into()
        )
    );
    let names: Vec<_> = (group["children"].as_array().into_iter().flatten())
        .map(|n| (n["role"].as_str(), n["name"].as_str()))
        .collect();
    assert_eq!(names, NOTES.map(|(name, _)| (Some("button"), Some(name))));
}

/// One card holds a slider, a field and a button of its own, above another card.
fn with_controls(s: &App, cx: &mut Cx<App>) -> El {
    let slider = el()
        .key("slider")
        .role("slider")
        .label("Effort")
        .focusable(true)
        .size(40.0, 10.0)
        .range_value(3.0, 0.0, 10.0)
        .on_step(|s: &mut App, by, _: &mut Tx| s.steps += by);
    let field = text_input(&s.field, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("field")
        .label("Title")
        .size(80.0, 20.0)
        .on_edit(|s: &mut App| &mut s.field);
    let archive = common::drive::button("archive");
    let group = notes();
    let first = col()
        .role("group")
        .label("Call Hollis")
        .size(200.0, 100.0)
        .child(slider)
        .child(field)
        .child(archive);
    let second = el().size(200.0, 100.0).role("button").label("Review");
    let cards = col()
        .child(group.item(s, &"Call Hollis", first))
        .child(group.item(s, &"Review", second));
    page(group.group(cx, "Notes", cards))
}

#[test]
fn a_control_inside_a_card_keeps_its_arrows_and_the_card_itself_moves_with_them() {
    let mut rt = run(app([NOTES[0], NOTES[3]]), with_controls);
    for control in ["slider", "field", "archive"] {
        focus(&mut rt, control);
        for key in [Key::Down, Key::Up, Key::End] {
            assert_eq!(press(&mut rt, key), control);
        }
    }
    assert_eq!(rt.state.steps, 0, "down, then up");
    focus(&mut rt, "slider");
    plain(&mut rt, Key::Up);
    assert_eq!(rt.state.steps, 1);
    focus(&mut rt, "notes/row/Call Hollis");
    assert_eq!(press(&mut rt, Key::Down), "Review");
    assert_eq!(rt.state.steps, 1);
}

fn wrapped(s: &App, cx: &mut Cx<App>) -> El {
    let cards = s.notes.iter().map(|note| {
        let card = card(note.name).size(100.0, 40.0);
        notes().item(s, &note.name, card)
    });
    notes().group(cx, "Notes", row().flex_wrap().w_full().children(cards))
}

#[test]
fn rows_that_wrap_at_a_new_width_need_nothing_from_the_app() {
    let names = ["1", "2", "3", "4", "5", "6"].map(|name| (name, (0.0, 0.0)));
    let mut rt = run(app(names), wrapped);
    rt.set_viewport((320.0, 480.0), 1.0);
    settle_layout(&mut rt);
    focus(&mut rt, "notes/row/2");
    assert_eq!(press(&mut rt, Key::Down), "5");
    assert_eq!(press(&mut rt, Key::Up), "2");
    rt.set_viewport((220.0, 480.0), 1.0);
    settle_layout(&mut rt);
    assert_eq!(press(&mut rt, Key::Down), "4");
    assert_eq!(press(&mut rt, Key::Left), "3");
    assert_eq!(
        press(&mut rt, Key::Left),
        "3",
        "not back to 2, the one before it in the list"
    );
}

fn settle_layout(rt: &mut Runtime<App>) {
    for _ in 0..60 {
        rt.frame(FRAME);
    }
}

/// Every action laid out at one place, and drawn around it by `El::offset`.
fn ring(s: &App, cx: &mut Cx<App>) -> El {
    let actions = s.notes.iter().map(|note| {
        let action = card(note.name)
            .size(30.0, 30.0)
            .absolute(150.0, 150.0)
            .offset(note.at.0, note.at.1);
        notes().item(s, &note.name, action)
    });
    notes().group(cx, "Actions", el().size(400.0, 400.0).children(actions))
}

#[test]
fn a_ring_drawn_by_offsets_moves_by_where_its_actions_are_drawn() {
    let around = [
        ("Copy", (0.0, -100.0)),
        ("Paste", (100.0, 0.0)),
        ("Cut", (0.0, 100.0)),
        ("Undo", (-100.0, 0.0)),
    ];
    let mut rt = run(app(around), ring);
    focus(&mut rt, "notes/row/Copy");
    assert_eq!(press(&mut rt, Key::Down), "Cut");
    assert_eq!(press(&mut rt, Key::Right), "Paste");
    assert_eq!(press(&mut rt, Key::Left), "Undo");
    assert_eq!(press(&mut rt, Key::Up), "Copy");
}

fn columns(s: &App, cx: &mut Cx<App>) -> El {
    let column = |second: bool| {
        let cards = (s.notes.iter())
            .filter(|note| (s.in_second_column == Some(note.name)) == second)
            .map(|note| notes().item(s, &note.name, card(note.name)));
        col().w(120.0).h(200.0).children(cards)
    };
    notes().group(cx, "Notes", row().child(column(false)).child(column(true)))
}

#[test]
fn focus_stays_on_a_card_the_app_moves_to_another_column_and_its_arrows_start_there() {
    let mut rt = run(app([NOTES[0], NOTES[2], NOTES[3]]), columns);
    focus(&mut rt, "notes/row/Lunch");
    rt.update(|s: &mut App, tx| {
        s.in_second_column = Some("Lunch");
        tx.instant();
    });
    settle(&mut rt);
    assert_eq!(focused(&rt), "notes/row/Lunch(ring)");
    assert_eq!(press(&mut rt, Key::Right), "Lunch");
    assert_eq!(press(&mut rt, Key::Left), "Call Hollis");
}

#[test]
fn focus_in_a_card_the_app_removes_goes_to_the_next_tab_stop_and_tab_still_finds_the_group() {
    let mut rt = run(app(NOTES), board);
    focus(&mut rt, "notes/row/Lunch");
    rt.update(|s: &mut App, _| s.notes.retain(|n| n.name != "Lunch"));
    settle(&mut rt);
    assert_eq!(focused(&rt), "notes/row/Call Hollis(ring)");
}

const ROWS: usize = 100;

/// Four notes in a long virtual list, at rows 0, 1, 2 and 99.
fn list(_: &App, cx: &mut Cx<App>) -> El {
    let build = |s: &App, i: usize| {
        let note = match i {
            0..=2 => s.notes.get(i),
            _ if i == ROWS - 1 => s.notes.get(3),
            _ => None,
        };
        el().h(24.0).children(note.map(|note| {
            let card = card(note.name).size(90.0, 24.0);
            notes().item(s, &note.name, card)
        }))
    };
    let rows = col()
        .key("rows")
        .growth(GrowthSpec::default())
        .virtual_rows(ROWS, 24.0, |_: &App, i| format!("row-{i}").into(), build);
    let list = col()
        .size(200.0, 120.0)
        .scroll(ScrollSpec::default())
        .child(rows);
    notes().group(cx, "Notes", list)
}

#[test]
fn a_row_the_virtual_list_has_not_built_is_no_target() {
    let mut rt = run(
        app(["first", "second", "third", "last"].map(|name| (name, (0.0, 0.0)))),
        list,
    );
    focus(&mut rt, "notes/row/first");
    assert_eq!(press(&mut rt, Key::End), "third");
    assert_eq!(press(&mut rt, Key::Down), "third");
}

#[test]
fn a_shortcut_focuses_the_tab_stop_and_says_when_there_is_none() {
    let mut rt = run(app(NOTES), board);
    focus(&mut rt, "notes/row/Gym");
    focus(&mut rt, "default");
    let mut moved = false;
    rt.update(|s: &mut App, tx| moved = notes().focus(s, tx));
    settle(&mut rt);
    assert!(moved);
    assert_eq!(focused(&rt), "notes/row/Gym(ring)");

    let mut rt = run(app([]), board);
    let mut moved = true;
    rt.update(|s: &mut App, tx| moved = notes().focus(s, tx));
    assert!(!moved);
}

#[test]
fn an_element_for_no_item_comes_back_as_it_was() {
    fn view(s: &App, _: &mut Cx<App>) -> El {
        let el = |key: &'static str| el().key(key).size(10.0, 10.0);
        col()
            .child(notes().item(s, &"Nobody", el("unlisted")))
            .child(notes().item(s, &"Gym", el("heading")))
    }
    let mut s = app(NOTES);
    s.notes[4].kind = RowKind::GroupHeader;
    let rt = run(s, view);
    let of = |key: &str| {
        (rt.elements().into_iter())
            .find(|e| e.key.as_deref() == Some(key))
            .map(|e| e.focusable)
    };
    assert_eq!((of("unlisted"), of("heading")), (Some(false), Some(false)));
}
