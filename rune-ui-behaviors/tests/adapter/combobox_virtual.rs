use crate::common;

use common::combobox::*;
use common::drive::*;
use rune::{Key, KeyEvent, Mods, Runtime};
use ui_behaviors::combobox::{Config, Value};

const ALT: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: true,
    cmd: false,
    logo: false,
};

fn towns_in(rows: Rows) -> Runtime<App> {
    let mut app = app(Config::default(), Value::Empty);
    app.town_rows = rows;
    let mut rt = runtime(app);
    focus(&mut rt, "town");
    rt
}

fn type_text(rt: &mut Runtime<App>, text: &str) {
    for c in text.chars() {
        typed(rt, &c.to_string());
    }
}

fn queue(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
}

fn built_rows(rt: &Runtime<App>) -> usize {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.key)
        .filter(|key| key.starts_with("town/row/"))
        .count()
}

fn in_view(rt: &Runtime<App>, key: &str) -> bool {
    let (list, row) = (rect(rt, "town-popup"), rect(rt, key));
    row[1] >= list[1] - 0.5 && row[1] + row[3] <= list[1] + list[3] + 0.5
}

fn read_as(rt: &Runtime<App>, name: &str) -> Vec<rune::rune_json::Value> {
    fn collect(v: &rune::rune_json::Value, name: &str, out: &mut Vec<rune::rune_json::Value>) {
        if v["role"] == "list-box-option" && v["name"] == name {
            out.push(v.clone());
        }
        for child in v["children"].as_array().into_iter().flatten() {
            collect(child, name, out);
        }
    }
    let mut out = Vec::new();
    collect(&rt.accessibility_json(), name, &mut out);
    out
}

fn matching(text: &str) -> Vec<u32> {
    (0..TOWNS)
        .filter(|id| town_name(*id).contains(text))
        .collect()
}

#[test]
fn only_the_options_near_the_viewport_are_built() {
    let mut rt = towns_in(Rows::Virtual);
    key(&mut rt, Key::Down, ALT);
    assert!(is_open(&rt, "town"));
    let built = built_rows(&rt);
    assert!(
        (TOWNS_IN_VIEW..60).contains(&built),
        "{built} of {TOWNS} rows built"
    );
    assert_eq!(node(&rt, "town/rows")["setSize"], TOWNS);
    assert_eq!(node(&rt, "town/row/2")["position"], 3);
    assert_eq!(highlighted(&rt, "town"), None);

    let mut rt = towns_in(Rows::All);
    key(&mut rt, Key::Down, ALT);
    assert_eq!(
        built_rows(&rt),
        TOWNS as usize,
        "the eager list builds them all"
    );
}

#[test]
fn the_highlighted_option_is_read_once_from_a_pinned_copy_at_its_filtered_place() {
    let mut rt = towns_in(Rows::Virtual);
    type_text(&mut rt, "1");
    let listed = matching("1");
    assert_eq!(&listed[..5], [1, 10, 11, 12, 13]);
    for _ in 0..3 {
        plain(&mut rt, Key::Down);
    }
    assert_eq!(
        node(&rt, "town")["activeDescendant"],
        "town/active/11",
        "the field names the pinned copy"
    );
    let read = read_as(&rt, "Town 011");
    assert_eq!(read.len(), 1, "one option carries its name: {read:?}");
    assert_eq!(read[0]["key"], "town/active/11");
    assert_eq!(
        read[0]["position"], 3,
        "its place among the filtered options"
    );
    assert_eq!(node(&rt, "town-popup")["setSize"], listed.len());
    assert_eq!(node(&rt, "town/rows")["setSize"], listed.len());
    assert!(mounted(&rt, "town/row/11"), "its own row is built");
    assert!(!has(&rt, "town/row/11"), "blank, and not read");

    let neighbour = read_as(&rt, "Town 010");
    assert_eq!(neighbour.len(), 1);
    assert_eq!(neighbour[0]["key"], "town/row/10");
    assert_eq!(neighbour[0]["position"], 2);

    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "town").as_deref(), Some("Town 012"));
    assert_eq!(
        read_as(&rt, "Town 011")[0]["key"],
        "town/row/11",
        "the row reads again"
    );
    assert_eq!(read_as(&rt, "Town 012").len(), 1);
    plain(&mut rt, Key::Down);
    assert_eq!(
        highlighted(&rt, "town").as_deref(),
        Some("Town 014"),
        "the disabled town is skipped"
    );
    assert_eq!(read_as(&rt, "Town 014")[0]["position"], 6);
}

#[test]
fn every_move_builds_and_reveals_its_row_in_the_keys_own_frame() {
    let mut rt = towns_in(Rows::Virtual);
    key(&mut rt, Key::Down, ALT);
    assert!(!mounted(&rt, "town/row/599"));
    queue(&mut rt, Key::Up);
    rt.frame(FRAME);
    assert!(
        mounted(&rt, "town/row/599"),
        "Up from nothing lands on the last town"
    );
    assert_eq!(node(&rt, "town")["activeDescendant"], "town/active/599");
    assert_eq!(read_as(&rt, "Town 599")[0]["position"], TOWNS);
    settle(&mut rt);
    assert!(in_view(&rt, "town/row/599"));
    assert!(
        in_view(&rt, "town/active/599"),
        "the pinned copy sits on its row"
    );

    queue(&mut rt, Key::Down);
    rt.frame(FRAME);
    assert!(mounted(&rt, "town/row/0"), "Down wraps to the first");
    assert_eq!(node(&rt, "town")["activeDescendant"], "town/active/0");
    settle(&mut rt);
    assert!(in_view(&rt, "town/row/0"));

    plain(&mut rt, Key::PageDown);
    let page = TOWNS_IN_VIEW as u32 - 1;
    assert_eq!(
        highlighted(&rt, "town"),
        Some(town_name(page)),
        "a page is the towns that fit, less one"
    );
    for _ in 0..10 {
        queue(&mut rt, Key::PageDown);
        rt.frame(FRAME);
        let key = node(&rt, "town")["activeDescendant"]
            .as_str()
            .expect("a highlight after every page")
            .to_owned();
        assert!(has(&rt, &key), "{key} is in the tree in the key's frame");
    }
    assert_eq!(highlighted(&rt, "town"), Some(town_name(page * 11)));
    settle(&mut rt);
    assert!(in_view(&rt, &format!("town/row/{}", page * 11)));
    assert_eq!(focused(&rt), "town(ring)");
}

#[test]
fn a_list_the_pointer_scrolled_away_keeps_its_highlighted_option_and_stays_put() {
    let mut rt = towns_in(Rows::Virtual);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    assert_eq!(highlighted(&rt, "town").as_deref(), Some("Town 001"));
    let (x, y) = center(&rt, "town-popup");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    let under_the_pointer = "Town 002";
    assert_eq!(
        highlighted(&rt, "town").as_deref(),
        Some(under_the_pointer),
        "the pointer moved onto the middle town"
    );
    for _ in 0..20 {
        rt.wheel(x, y, -400.0);
        for _ in 0..4 {
            rt.frame(FRAME);
        }
    }
    for _ in 0..20 {
        rt.frame(FRAME);
    }
    assert!(!mounted(&rt, "town/row/2"), "its row is no longer built");
    let descendant = node(&rt, "town")["activeDescendant"].clone();
    assert_eq!(
        descendant, "town/active/2",
        "towns scrolling under a resting pointer take no highlight"
    );
    let read = read_as(&rt, under_the_pointer);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0]["position"], 3);
    assert!(
        !in_view(&rt, "town/active/2"),
        "the pinned copy is out of view"
    );
    assert_eq!(focused(&rt), "town(ring)", "the wheel moves no focus");

    let first_in_view = |rt: &Runtime<App>| {
        (0..TOWNS).find(|id| {
            let key = format!("town/row/{id}");
            mounted(rt, &key) && in_view(rt, &key)
        })
    };
    let resting = first_in_view(&rt).expect("a town in view");
    assert!(
        resting > 50,
        "scrolled far: town {resting} is first in view"
    );
    for _ in 0..10 {
        rt.frame(FRAME);
    }
    assert_eq!(first_in_view(&rt), Some(resting), "no poll scrolls it back");

    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(highlighted(&rt, "town").as_deref(), Some("Town 004"));
    assert!(in_view(&rt, "town/row/4"), "the next move reveals its row");
}

#[test]
fn the_pointer_highlights_and_commits_in_a_virtual_list() {
    let mut rt = towns_in(Rows::Virtual);
    key(&mut rt, Key::Down, ALT);
    hover(&mut rt, "town/row/4");
    rt.frame(FRAME);
    assert_eq!(highlighted(&rt, "town").as_deref(), Some("Town 004"));
    assert_eq!(read_as(&rt, "Town 004").len(), 1);
    assert_eq!(focused(&rt), "town(ring)", "hovering moves no focus");

    hover(&mut rt, "town/row/3");
    rt.frame(FRAME);
    assert_eq!(
        highlighted(&rt, "town").as_deref(),
        Some("Town 004"),
        "a disabled town takes no highlight"
    );

    let (x, y) = center(&rt, "town/active/4");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        rt.state.town_log,
        ["option:Town 004"],
        "a press on the pinned copy commits"
    );
    assert_eq!(shown(&rt, "town"), "Town 004");
    assert!(!is_open(&rt, "town"));
    assert_eq!(focused(&rt), "town");

    key(&mut rt, Key::Down, ALT);
    click(&mut rt, "town/row/1");
    assert_eq!(rt.state.town_log, ["option:Town 004", "option:Town 001"]);
    key(&mut rt, Key::Down, ALT);
    assert_eq!(
        selected(&rt, "town"),
        ["Town 001"],
        "the value's option reads selected"
    );
}

#[test]
fn an_eager_and_a_virtual_list_behave_alike() {
    type Step = fn(&mut Runtime<App>);
    let steps: [Step; 9] = [
        |rt| type_text(rt, "2"),
        |rt| plain(rt, Key::Down),
        |rt| plain(rt, Key::Down),
        |rt| plain(rt, Key::Up),
        |rt| plain(rt, Key::Up),
        |rt| plain(rt, Key::Enter),
        |rt| key(rt, Key::Down, ALT),
        |rt| plain(rt, Key::Up),
        |rt| plain(rt, Key::Escape),
    ];
    let trace = |rows| {
        let mut rt = towns_in(rows);
        let mut seen = Vec::new();
        for step in steps {
            step(&mut rt);
            seen.push((
                shown(&rt, "town"),
                is_open(&rt, "town"),
                highlighted(&rt, "town"),
                announced(&rt),
                rt.state.town_log.clone(),
            ));
        }
        seen
    };
    let (eager, virtual_rows) = (trace(Rows::All), trace(Rows::Virtual));
    for (step, (eager, virtual_rows)) in eager.iter().zip(&virtual_rows).enumerate() {
        assert_eq!(eager, virtual_rows, "after step {step}");
    }
    let listed = matching("2").len();
    assert_eq!(eager[0].3, format!("{listed} results"));
    assert_eq!(
        eager[4].2.as_deref(),
        Some("Town 592"),
        "Up wrapped to the last match"
    );
    assert_eq!(eager[5].4, ["option:Town 592"]);
    assert_eq!(eager[7].2.as_deref(), Some("Town 599"));
    assert_eq!(eager[8].0, "Town 592", "Escape leaves the value's text");
}

#[test]
fn the_values_option_reads_selected_once_its_row_is_built() {
    for rows in [Rows::All, Rows::Virtual] {
        let mut rt = towns_in(rows);
        plain(&mut rt, Key::Up);
        plain(&mut rt, Key::Up);
        plain(&mut rt, Key::Enter);
        assert_eq!(rt.state.town_log, ["option:Town 598"], "{rows:?}");
        key(&mut rt, Key::Down, ALT);
        plain(&mut rt, Key::Up);
        assert_eq!(
            highlighted(&rt, "town").as_deref(),
            Some("Town 599"),
            "{rows:?}"
        );
        assert_eq!(selected(&rt, "town"), ["Town 598"], "{rows:?}");
    }
}
