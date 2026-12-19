use rune::{Cx, El, Key, LineCap, Shape, Tx, canvas, col, el, row, text};
use rune_ui_behaviors::testing::{
    ConnectPattern, ExpectedConnectWords, ExpectedConnection, Pattern,
};
use rune_ui_behaviors::{Connect, lens};
use ui_behaviors::Item;
use ui_behaviors::connect::Role;

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// A table of the schema: where it sits on the board, and the side its ports are on.
struct Table {
    name: &'static str,
    at: (f32, f32),
    ports_right: bool,
}

const TABLES: [Table; 3] = [
    Table {
        name: "orders",
        at: (16.0, 60.0),
        ports_right: true,
    },
    Table {
        name: "customers",
        at: (340.0, 16.0),
        ports_right: false,
    },
    Table {
        name: "products",
        at: (340.0, 150.0),
        ports_right: false,
    },
];

const WIDTH: f32 = 180.0;
const HEADER: f32 = 30.0;
const ROW: f32 = 28.0;
const DOT: f32 = 12.0;
const BOARD: (f32, f32) = (540.0, 290.0);

/// A column, which is a port: its key is `table.column`.
pub struct Column {
    key: &'static str,
    table: usize,
    row: usize,
    kind: &'static str,
    primary: bool,
}

impl Item for Column {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.key
    }
    fn label(&self) -> &str {
        self.key
    }
}

impl Column {
    fn name(&self) -> &'static str {
        self.key.split_once('.').map_or(self.key, |(_, name)| name)
    }

    /// The center of its port, on the table's edge, in the board's points.
    fn port(&self) -> (f32, f32) {
        let table = &TABLES[self.table];
        let x = table.at.0 + if table.ports_right { WIDTH } else { 0.0 };
        let y = table.at.1 + HEADER + ROW * self.row as f32 + ROW / 2.0;
        (x, y)
    }
}

pub struct ConnectStory {
    columns: Vec<Column>,
    connect: ui_behaviors::Connect<&'static str>,
    /// Each foreign key and the key it points at.
    relations: Vec<(&'static str, &'static str)>,
    made: usize,
    /// The last relation made, as its readout names it.
    last: String,
    slot: Slot,
}

staged!(ConnectStory);

fn init() -> ConnectStory {
    let column = |key, table, row, kind, primary| Column {
        key,
        table,
        row,
        kind,
        primary,
    };
    ConnectStory {
        columns: vec![
            column("orders.id", 0, 0, "uuid", true),
            column("orders.customer_id", 0, 1, "uuid", false),
            column("orders.product_id", 0, 2, "uuid", false),
            column("orders.quantity", 0, 3, "int", false),
            column("customers.id", 1, 0, "uuid", true),
            column("customers.name", 1, 1, "text", false),
            column("products.id", 2, 0, "uuid", true),
            column("products.title", 2, 1, "text", false),
            column("products.price", 2, 2, "decimal", false),
        ],
        connect: ui_behaviors::Connect::new(),
        relations: vec![("orders.customer_id", "customers.id")],
        made: 0,
        last: String::new(),
        slot: Slot::default(),
    }
}

fn column<'s>(s: &'s ConnectStory, key: &str) -> Option<&'s Column> {
    s.columns.iter().find(|c| c.key == key)
}

/// Columns of one type in two tables, one of them a primary key, as in vercel's schema example.
fn relates(s: &ConnectStory, from: &&'static str, to: &&'static str) -> bool {
    let (Some(from), Some(to)) = (column(s, from), column(s, to)) else {
        return false;
    };
    from.table != to.table && from.kind == to.kind && from.primary != to.primary
}

/// A relation points from the foreign key to the primary key, whichever end the line started
/// from, and replaces the one the foreign key had.
fn relate(s: &mut ConnectStory, from: &'static str, to: &'static str, _: &mut Tx) -> bool {
    let primary = column(s, from).is_some_and(|c| c.primary);
    let (foreign, key) = if primary { (to, from) } else { (from, to) };
    s.relations.retain(|r| r.0 != foreign);
    s.relations.push((foreign, key));
    s.made += 1;
    s.last = format!("{foreign} to {key}");
    true
}

fn schema() -> Connect<ConnectStory, Vec<Column>> {
    Connect::new("schema", lens!(ConnectStory => columns, connect))
        .can_connect(relates)
        .on_connect(relate)
}

fn port(p: Pal, s: &ConnectStory, wire: &Connect<ConnectStory, Vec<Column>>, c: &Column) -> El {
    let (x, y) = c.port();
    let (fill, ring) = match s.connect.role(&c.key) {
        Some(Role::Source) => (p.accent, p.accent),
        Some(Role::Target) => (p.accent, p.text),
        Some(Role::Candidate) => (p.accent_soft, p.accent),
        _ => (p.surface, p.line),
    };
    let points_to = s.relations.iter().find(|r| r.0 == c.key);
    let look = el()
        .absolute(x - DOT / 2.0, y - DOT / 2.0)
        .size(DOT, DOT)
        .radius(DOT / 2.0)
        .fill(fill)
        .outline(1.5, 0.0, ring)
        .hover(p.hover)
        .focus_ring(2.0, 2.0, p.accent)
        .description(match points_to {
            Some((_, key)) => format!("{}, points to {key}.", c.kind),
            None => c.kind.to_owned(),
        });
    wire.port(s, &c.key, look)
}

fn table(p: Pal, s: &ConnectStory, index: usize) -> El {
    let t = &TABLES[index];
    let rows = (s.columns.iter().filter(|c| c.table == index)).map(|c| {
        let name = match c.primary {
            true => format!("{} (key)", c.name()),
            false => c.name().to_owned(),
        };
        row()
            .h(ROW)
            .px(12.0)
            .center_y()
            .gap(8.0)
            .child(text(name).font(look::SMALL).color(p.text).w(110.0))
            .child(text(c.kind).font(look::SMALL).color(p.muted))
    });
    col()
        .absolute(t.at.0, t.at.1)
        .w(WIDTH)
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .clip_rounded(look::RADIUS)
        .a11y_hidden()
        .child(
            row()
                .h(HEADER)
                .px(12.0)
                .center_y()
                .fill(p.sunken)
                .child(text(t.name).font(look::SMALL_STRONG).color(p.text)),
        )
        .children(rows)
}

/// The saved relations and the line being drawn, out of the accessibility tree.
fn lines(p: Pal, s: &ConnectStory) -> El {
    let mut shape = Shape::new();
    for (from, to) in &s.relations {
        if let (Some(from), Some(to)) = (column(s, from), column(s, to)) {
            let (a, b) = (from.port(), to.port());
            shape = shape.line([a.0, a.1], [b.0, b.1], 1.5, LineCap::Round, p.muted);
        }
    }
    if let Some(draft) = s.connect.draft() {
        let (a, b) = draft.line();
        let (a, b) = ([a.x as f32, a.y as f32], [b.x as f32, b.y as f32]);
        shape = shape.line(a, b, 2.0, LineCap::Round, p.accent);
    }
    canvas(shape)
        .absolute(0.0, 0.0)
        .size(BOARD.0, BOARD.1)
        .inert()
        .a11y_hidden()
}

fn view(s: &ConnectStory, cx: &mut Cx<ConnectStory>) -> El {
    let p = look::pal(cx);
    let wire = schema();
    let board = el()
        .size(BOARD.0, BOARD.1)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .role("group")
        .label("Schema")
        .description("Enter on a column starts a relation. Arrows choose a key, Enter relates.")
        .children((0..TABLES.len()).map(|i| table(p, s, i)))
        .child(lines(p, s))
        .children(s.columns.iter().map(|c| port(p, s, &wire, c)));
    let relations = (s.relations.iter()).map(|(from, to)| format!("{from} → {to}"));
    look::page(
        p,
        "Connect",
        "Drag from a column's dot to a key of its type, or press one and then the other. Enter \
         starts from the keyboard, the arrows choose a key and Enter relates. Escape lets go.",
    )
    .child(row().child(look::stop::<ConnectStory>(p, "before", "Before")))
    .child(row().child(wire.board(board)))
    .child(row().child(look::stop::<ConnectStory>(p, "after", "After")))
    .child(
        look::readouts()
            .child(look::readout(p, "made", "Relations made", s.made))
            .child(
                // A readout as wide as its words, which name the last relation for the check.
                el().key("last")
                    .role("status")
                    .label(s.last.clone())
                    .child(text(s.last.clone()).font(look::SMALL).color(p.muted)),
            )
            .child(look::caption(p, &relations.collect::<Vec<_>>().join(", "))),
    )
}

fn pattern(s: &ConnectStory) -> Pattern {
    Pattern::Connect(Box::new(ConnectPattern {
        board_key: "schema".into(),
        ports: s.columns.iter().map(|c| c.key.to_owned()).collect(),
        works: ExpectedConnection {
            from: "orders.product_id".into(),
            to: "products.id".into(),
            arrows: vec![(Key::Right, "To products.id.".into())],
            shown: "orders.product_id to products.id".into(),
        },
        refused: "customers.name".into(),
        alone: "orders.quantity".into(),
        words: ExpectedConnectWords {
            start: "Connecting from orders.product_id. Arrows choose a port, Enter connects, \
                    Escape cancels."
                .into(),
            connect: "Connected orders.product_id to products.id.".into(),
            cancel: "Canceled.".into(),
        },
        connections_key: "made".into(),
        last_connection_key: "last".into(),
        outside_key: "after".into(),
    }))
}

const SCHEMA_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto orders.id"),
    Step::key(Press::Tab, "Tab onto orders.customer_id"),
    Step::key(Press::Tab, "Tab onto orders.product_id"),
    Step::key(Press::Enter, "Enter starts a relation"),
    Step::key(Press::Right, "Right points it at products.id"),
    Step::key(Press::Enter, "Enter relates the two"),
    Step::key(Press::Tab, "Tab onto orders.quantity"),
    Step::key(Press::Enter, "No other int column: nothing starts"),
    Step::key(Press::Tab, "Shift Tab back to orders.product_id").shift(),
    Step::key(Press::Space, "Space starts again"),
    Step::key(Press::Escape, "Escape lets go"),
];

pub static DEF: Def<ConnectStory> = Def {
    path: "Direct manipulation/Connect",
    init,
    view,
    poll: None,
    size: (640.0, 520.0),
    widget: "schema",
    variants: &[Variant {
        name: "Schema",
        apply: |_| {},
        start: "before",
        script: SCHEMA_KEYS,
        pattern: Some(pattern),
    }],
};
