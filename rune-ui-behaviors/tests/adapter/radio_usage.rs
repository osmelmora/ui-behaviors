use crate::common;

use common::drive::{FRAME, SHIFT, click, focus, focused, node, plain, space, states};
use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::{RadioGroup, lens};
use ui_behaviors::{Item, LayoutDirection, Orientation};

struct Speed {
    name: &'static str,
    sold_out: bool,
}

impl Item for Speed {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.sold_out
    }
}

struct Checkout {
    speeds: Vec<Speed>,
    speed: ui_behaviors::RadioGroup<&'static str>,
    changes: Vec<&'static str>,
    app_keys: Vec<String>,
    orders: usize,
    dir: LayoutDirection,
    segmented: bool,
}

fn speeds() -> RadioGroup<Checkout, Vec<Speed>> {
    RadioGroup::new("speed", lens!(Checkout => speeds, speed))
        .radio(|_, radio| text(radio.label.to_string()).size(80.0, 24.0))
        .required(true)
        .on_change(|s: &mut Checkout, speed, _: &mut Tx| s.changes.push(speed))
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(80.0, 24.0)
        .on_key(|_: &mut Checkout, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &Checkout, cx: &mut Cx<Checkout>) -> El {
    let group = match s.segmented {
        true => speeds().orientation(Orientation::Horizontal).view(
            s,
            cx,
            row().gap(2.0),
            "Delivery",
            s.dir,
        ),
        false => speeds().view(s, cx, col().gap(4.0), "Delivery", s.dir),
    };
    col()
        .child(stop("before"))
        .child(group)
        .child(stop("after"))
        .child(
            el().key("standard")
                .role("button")
                .label("Pick standard")
                .size(80.0, 24.0)
                .on_press(|s: &mut Checkout| {
                    let Checkout { speeds, speed, .. } = s;
                    speed.check(speeds, &"Standard");
                }),
        )
        .child(
            el().key("order")
                .role("button")
                .label("Order")
                .size(80.0, 24.0)
                .default_button()
                .on_press(|s: &mut Checkout| s.orders += 1),
        )
        .on_key(|s: &mut Checkout, ev: &KeyEvent, _: &mut Tx| {
            s.app_keys.push(format!("{:?}", ev.key));
            false
        })
}

fn web_focus_view(s: &Checkout, cx: &mut Cx<Checkout>) -> El {
    cx.web_focus();
    view(s, cx)
}

fn group_only_view(s: &Checkout, cx: &mut Cx<Checkout>) -> El {
    speeds().view(s, cx, col().gap(4.0), "Delivery", s.dir)
}

type View = fn(&Checkout, &mut Cx<Checkout>) -> El;

fn checkout(dir: LayoutDirection, segmented: bool) -> Runtime<Checkout> {
    open(view, dir, segmented)
}

fn open(view: View, dir: LayoutDirection, segmented: bool) -> Runtime<Checkout> {
    let speeds = [
        ("Standard", false),
        ("Express", true),
        ("Overnight", false),
        ("Pickup", false),
    ]
    .map(|(name, sold_out)| Speed { name, sold_out })
    .into();
    let state = Checkout {
        speeds,
        speed: ui_behaviors::RadioGroup::new(),
        changes: Vec::new(),
        app_keys: Vec::new(),
        orders: 0,
        dir,
        segmented,
    };
    let mut rt = Runtime::new(state, view, (480.0, 320.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn key(rt: &mut Runtime<Checkout>, key: Key, mods: Mods) -> String {
    common::drive::key(rt, key, mods);
    focused(rt)
}

fn checked(rt: &Runtime<Checkout>) -> Vec<String> {
    node(rt, "speed")["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|radio| states(radio).contains(&"checked"))
        .map(|radio| radio["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn ax_click(rt: &mut Runtime<Checkout>, key: &str) {
    rt.accessibility_action(key, Ak::Click, None);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn the_keyboard_enters_on_the_first_radio_and_every_arrow_checks_the_next_enabled_one() {
    let mut rt = checkout(LayoutDirection::LeftToRight, false);
    focus(&mut rt, "before");
    assert_eq!(
        key(&mut rt, Key::Tab, Mods::default()),
        "speed/row/Standard(ring)"
    );
    assert_eq!(checked(&rt), Vec::<String>::new(), "Tab checks nothing");

    let plain_key = |rt: &mut Runtime<Checkout>, k| key(rt, k, Mods::default());
    assert_eq!(plain_key(&mut rt, Key::Down), "speed/row/Overnight(ring)");
    assert_eq!(plain_key(&mut rt, Key::Right), "speed/row/Pickup(ring)");
    assert_eq!(plain_key(&mut rt, Key::Right), "speed/row/Standard(ring)");
    assert_eq!(plain_key(&mut rt, Key::Left), "speed/row/Pickup(ring)");
    assert_eq!(plain_key(&mut rt, Key::Up), "speed/row/Overnight(ring)");
    assert_eq!(checked(&rt), ["Overnight"]);
    assert_eq!(
        rt.state.changes,
        ["Overnight", "Pickup", "Standard", "Pickup", "Overnight"]
    );

    assert_eq!(plain_key(&mut rt, Key::Tab), "after(ring)");
    assert_eq!(
        key(&mut rt, Key::Tab, SHIFT),
        "speed/row/Overnight(ring)",
        "Shift+Tab comes back on the checked radio"
    );
}

#[test]
fn space_a_press_and_an_assistive_click_check_and_only_the_press_moves_focus() {
    let mut rt = checkout(LayoutDirection::LeftToRight, false);
    focus(&mut rt, "speed/row/Pickup");
    space(&mut rt);
    assert_eq!(checked(&rt), ["Pickup"]);

    click(&mut rt, "speed/row/Overnight");
    assert_eq!(checked(&rt), ["Overnight"]);
    assert_eq!(focused(&rt), "speed/row/Overnight");

    ax_click(&mut rt, "speed/row/Standard");
    assert_eq!(checked(&rt), ["Standard"]);
    assert_eq!(focused(&rt), "speed/row/Overnight");
    assert_eq!(
        key(&mut rt, Key::Tab, Mods::default()),
        "after(ring)",
        "Tab leaves from the focused radio, not the checked one"
    );

    click(&mut rt, "speed/row/Express");
    ax_click(&mut rt, "speed/row/Express");
    assert_eq!(
        checked(&rt),
        ["Standard"],
        "a sold-out speed is never checked"
    );
    assert_eq!(rt.state.changes, ["Pickup", "Overnight", "Standard"]);
}

#[test]
fn enter_orders_home_and_end_stay_put_and_other_keys_reach_the_app() {
    let mut rt = checkout(LayoutDirection::LeftToRight, false);
    focus(&mut rt, "speed/row/Overnight");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.orders, 1);
    for k in [Key::Home, Key::End] {
        plain(&mut rt, k);
        assert_eq!(focused(&rt), "speed/row/Overnight(ring)");
    }
    common::drive::key(&mut rt, Key::Down, SHIFT);
    plain(&mut rt, Key::Text("p".into()));
    assert_eq!(focused(&rt), "speed/row/Overnight(ring)");
    assert_eq!(checked(&rt), Vec::<String>::new());
    assert_eq!(rt.state.app_keys, ["Enter", "Down", "Text(\"p\")"]);
}

#[test]
fn the_app_checks_a_radio_with_no_change_callback_and_the_tab_stop_follows() {
    let mut rt = checkout(LayoutDirection::LeftToRight, false);
    focus(&mut rt, "speed/row/Pickup");
    plain(&mut rt, Key::Up);
    assert_eq!(checked(&rt), ["Overnight"]);
    ax_click(&mut rt, "standard");
    assert_eq!(checked(&rt), ["Standard"]);
    assert_eq!(rt.state.changes, ["Overnight"]);
    focus(&mut rt, "before");
    assert_eq!(
        key(&mut rt, Key::Tab, Mods::default()),
        "speed/row/Standard(ring)"
    );
}

#[test]
fn the_group_reads_its_name_size_and_required_and_each_radio_its_state() {
    let mut rt = checkout(LayoutDirection::LeftToRight, false);
    focus(&mut rt, "speed/row/Overnight");
    space(&mut rt);
    let group = node(&rt, "speed");
    assert_eq!(
        (
            group["role"].as_str(),
            group["name"].as_str(),
            group["setSize"].as_u64(),
            group.get("orientation"),
            states(&group),
        ),
        (
            Some("radio-group"),
            Some("Delivery"),
            Some(4),
            None,
            vec!["required"]
        )
    );
    let radios: Vec<_> = group["children"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|radio: &Value| {
            (
                radio["role"].as_str().unwrap_or_default().to_owned(),
                radio["name"].as_str().unwrap_or_default().to_owned(),
                radio["position"].as_u64(),
                states(radio).join(" "),
            )
        })
        .collect();
    let expected = [
        ("Standard", 1, "unchecked"),
        ("Express", 2, "disabled unchecked"),
        ("Overnight", 3, "focused checked"),
        ("Pickup", 4, "unchecked"),
    ]
    .map(|(name, position, states)| {
        (
            "radio-button".to_owned(),
            name.to_owned(),
            Some(position),
            states.to_owned(),
        )
    });
    assert_eq!(radios, expected);
}

#[test]
fn a_right_to_left_segmented_control_reads_horizontal_and_left_goes_on() {
    let mut rt = checkout(LayoutDirection::RightToLeft, true);
    assert_eq!(node(&rt, "speed")["orientation"], "horizontal");
    let x = |rt: &Runtime<Checkout>, key: &str| common::drive::rect(rt, key)[0];
    assert!(x(&rt, "speed/row/Overnight") < x(&rt, "speed/row/Standard"));
    focus(&mut rt, "speed/row/Standard");
    assert_eq!(
        key(&mut rt, Key::Left, Mods::default()),
        "speed/row/Overnight(ring)"
    );
    assert_eq!(
        key(&mut rt, Key::Right, Mods::default()),
        "speed/row/Standard(ring)"
    );
    assert_eq!(rt.state.changes, ["Overnight", "Standard"]);
}

#[test]
fn under_web_focus_enter_checks_nothing_and_a_press_still_checks() {
    for full_keyboard_access in [true, false] {
        let mut rt = open(web_focus_view, LayoutDirection::LeftToRight, false);
        rt.set_full_keyboard_access(full_keyboard_access);
        focus(&mut rt, "speed/row/Overnight");
        plain(&mut rt, Key::Enter);
        assert_eq!(focused(&rt), "speed/row/Overnight(ring)");
        assert_eq!(checked(&rt), Vec::<String>::new());
        assert_eq!(rt.state.changes, Vec::<&str>::new());
        assert_eq!(rt.state.app_keys, ["Enter"]);
        assert_eq!(
            rt.state.orders, 0,
            "Rune presses the focused radio on Enter, so no default button"
        );

        click(&mut rt, "speed/row/Pickup");
        ax_click(&mut rt, "speed/row/Standard");
        assert_eq!(rt.state.changes, ["Pickup", "Standard"]);
    }
}

#[test]
fn replacing_every_row_moves_focus_to_the_new_tab_stop() {
    for view in [view as View, group_only_view] {
        for full_keyboard_access in [true, false] {
            let mut rt = open(view, LayoutDirection::LeftToRight, false);
            rt.set_full_keyboard_access(full_keyboard_access);
            focus(&mut rt, "speed/row/Standard");
            assert_eq!(
                key(&mut rt, Key::Down, Mods::default()),
                "speed/row/Overnight(ring)"
            );
            rt.update(|s, _| {
                s.speeds = vec![Speed {
                    name: "Drone",
                    sold_out: false,
                }]
            });
            common::drive::settle(&mut rt);
            assert_eq!(focused(&rt), "speed/row/Drone(ring)");
            space(&mut rt);
            assert_eq!(checked(&rt), ["Drone"]);
            assert_eq!(rt.state.changes, ["Overnight", "Drone"]);
        }
    }
}
