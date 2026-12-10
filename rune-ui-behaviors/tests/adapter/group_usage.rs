use crate::common;

use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Transition, Tx, col, text};
use rune_ui_behaviors::{
    Combobox, ComboboxState, Layer, NativeListbox, NativeState, Select, Window, lens, window,
};
use ui_behaviors::combobox::{Combobox as Machine, Config, Value};
use ui_behaviors::{Overlays, Select as SelectState};

use common::{FRAME, Fruit, GROUPED};

const WINDOW: Window<App> = window!(App => overlays);
const ROW: f32 = 22.0;
const GAP: f32 = 9.0;
const WIDTH: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Adapter {
    Native,
    Select,
    Combobox,
}

const ADAPTERS: [Adapter; 3] = [Adapter::Native, Adapter::Select, Adapter::Combobox];

struct App {
    overlays: Overlays,
    fruits: Vec<Fruit>,
    native: NativeState<&'static str>,
    select: SelectState<&'static str>,
    combobox: ComboboxState<&'static str>,
    adapter: Adapter,
    group_gap: Option<f32>,
}

fn label(_: &App, row: &rune_ui_behaviors::RowView<'_, &'static str>) -> El {
    text(row.label.to_string()).h(ROW)
}

fn native(s: &App) -> NativeListbox<App, Vec<Fruit>> {
    let list = NativeListbox::new("fruit", lens!(App => fruits, native)).row(label);
    match s.group_gap {
        Some(gap) => list.group(move |_| col().w_full().gap(gap)),
        None => list,
    }
}

fn select(s: &App) -> Select<App, Vec<Fruit>> {
    let list = Select::new("fruit", WINDOW, lens!(App => fruits, select))
        .surface(|_| col().w(WIDTH).gap(GAP))
        .row(label)
        .transition(Transition::none());
    match s.group_gap {
        Some(gap) => list.group(move |_| col().w_full().gap(gap)),
        None => list,
    }
}

fn combobox(s: &App) -> Combobox<App, Vec<Fruit>> {
    let list = Combobox::new("fruit", WINDOW, lens!(App => fruits, combobox))
        .field(|_, field| field.size(WIDTH, ROW))
        .surface(|_| col().w(WIDTH).gap(GAP))
        .row(label)
        .transition(Transition::none());
    match s.group_gap {
        Some(gap) => list.group(move |_| col().w_full().gap(gap)),
        None => list,
    }
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll_with(s, now, tx, &[&|s, now, tx| combobox(s).poll(s, now, tx)])
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let list = match s.adapter {
        Adapter::Native => native(s).view(s, cx, col().size(WIDTH, 12.0 * ROW).gap(GAP), "Fruit"),
        Adapter::Select => select(s).view(s, cx, "Fruit", &mut layer),
        Adapter::Combobox => combobox(s).view(s, cx, text("Fruit"), &mut layer, |parts| {
            col().child(parts.label).child(parts.field)
        }),
    };
    layer
        .mount(col().child(list))
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn frames(rt: &mut Runtime<App>) {
    for _ in 0..3 {
        rt.frame(FRAME);
    }
}

fn shown(adapter: Adapter, group_gap: Option<f32>) -> Runtime<App> {
    let fruits: Vec<Fruit> = GROUPED.map(Fruit::from).into();
    let machine = Machine::new(&fruits, Value::Empty, Config::default()).expect("no value");
    let app = App {
        overlays: Overlays::new(),
        fruits,
        native: NativeState::single(None, false),
        select: SelectState::new(None),
        combobox: ComboboxState::new(machine),
        adapter,
        group_gap,
    };
    let mut rt = Runtime::new(app, view, (320.0, 480.0), Env::default());
    rt.poll = Some(poll);
    frames(&mut rt);
    if adapter != Adapter::Native {
        rt.update(|_, tx| tx.focus("fruit", true));
        frames(&mut rt);
        rt.key(KeyEvent {
            key: Key::Down,
            mods: Mods::default(),
        });
        frames(&mut rt);
    }
    rt
}

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

fn step(rt: &Runtime<App>, from: &str, to: &str) -> f32 {
    rect(rt, &format!("fruit/row/{to}"))[1] - rect(rt, &format!("fruit/row/{from}"))[1]
}

#[test]
fn a_gap_on_the_group_container_spaces_options_in_a_group_as_the_host_spaces_rows_outside_one() {
    for adapter in ADAPTERS {
        let rt = shown(adapter, Some(GAP));
        assert_eq!(step(&rt, "Apple", "Quince"), ROW + GAP, "{adapter:?}");
        assert_eq!(step(&rt, "Rule", "Banana"), ROW + GAP, "{adapter:?}");
    }
}

#[test]
fn the_default_group_container_stacks_its_rows_with_no_gap_across_the_lists_width() {
    for adapter in ADAPTERS {
        let rt = shown(adapter, None);
        assert_eq!(step(&rt, "Apple", "Quince"), ROW, "{adapter:?}");
        assert_eq!(step(&rt, "Rule", "Banana"), ROW + GAP, "{adapter:?}");
        assert_eq!(rect(&rt, "fruit/group/Pome")[2], WIDTH, "{adapter:?}");
    }
}
