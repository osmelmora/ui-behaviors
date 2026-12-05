use rune::{Cx, El, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{HoverCardPattern, Pattern};
use rune_ui_behaviors::{HoverCard, Layer, Window, window};
use ui_behaviors::Overlays;

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct HoverCardStory {
    overlays: Overlays,
    outside: usize,
    followed: usize,
    slot: Slot,
}

staged!(HoverCardStory);

const WINDOW: Window<HoverCardStory> = window!(HoverCardStory => overlays);

const ADA: &str = "Ada Lovelace wrote the first program, for the Analytical Engine.";
const GRACE: &str = "Grace Hopper wrote the first compiler.";

fn link(p: Pal, name: &str) -> El {
    row()
        .h(22.0)
        .px(2.0)
        .center_y()
        .radius(4.0)
        .role("link")
        .label(name.to_owned())
        .focus_ring(2.0, 1.0, p.accent)
        .on_press(|s: &mut HoverCardStory| s.followed += 1)
        .press_on_return()
        .child(text(name.to_owned()).font(look::STRONG).color(p.accent))
}

fn profile(p: Pal, inner: &Layer<HoverCardStory>, name: &str, bio: &'static str) -> El {
    col()
        .gap(8.0)
        .child(text(name.to_owned()).font(look::STRONG).color(p.text))
        .child(look::caption(p, bio))
        .child(
            row()
                .gap(8.0)
                .child(look::stop::<HoverCardStory>(
                    p,
                    &inner.key("profile"),
                    "View profile",
                ))
                .child(look::stop::<HoverCardStory>(
                    p,
                    &inner.key("posts"),
                    "Posts",
                )),
        )
}

fn view(s: &HoverCardStory, cx: &mut Cx<HoverCardStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let card = HoverCard::new("profile", WINDOW)
        .transition(Transition::none())
        .surface(move |_| look::surface(p).w(280.0).padding(14.0));
    let ada = card.view(s, cx, &mut layer, "ada", link(p, "@ada"), |_, _, inner| {
        profile(p, inner, "Ada Lovelace", ADA)
    });
    let grace = card.view(
        s,
        cx,
        &mut layer,
        "grace",
        link(p, "@grace"),
        |_, _, inner| profile(p, inner, "Grace Hopper", GRACE),
    );
    let byline = |words: &str, author: El| {
        row()
            .gap(6.0)
            .center_y()
            .child(look::label(p, words))
            .child(author)
    };
    let page = look::page(p, "Hover card", "The pointer or keyboard focus resting on a link 0.6 s opens its card. Tab moves into the card, the pointer can cross to it, and the card moves to the other link at once.")
        .child(
            row()
                .gap(14.0)
                .center_y()
                .child(look::outside(p, s.outside, |s: &mut HoverCardStory| s.outside += 1).focusable(true))
                .child(look::readout(p, "followed", "Links followed", s.followed))
                .child(el().key("away").w(120.0).h(30.0)),
        )
        .child(row().child(look::stop::<HoverCardStory>(p, "before", "Before")))
        .child(byline("Written by", ada))
        .child(row().child(look::stop::<HoverCardStory>(p, "after", "After")))
        .child(el().h(130.0))
        .child(byline("Reviewed by", grace));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn poll(s: &mut HoverCardStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll(s, now, tx)
}

fn pattern(_: &HoverCardStory) -> Pattern {
    Pattern::HoverCard(HoverCardPattern {
        trigger_key: "ada".into(),
        trigger_name: "@ada".into(),
        second_trigger_key: "grace".into(),
        second_trigger_name: "@grace".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        text: ADA.into(),
        second_text: GRACE.into(),
        stops: vec!["ada/profile".into(), "ada/posts".into()],
        away_key: "away".into(),
        outside_key: "outside".into(),
        followed_key: "followed".into(),
        delay: 0.6,
        close_delay: 0.3,
    })
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to @ada opens its card after 0.6 s"),
    Step::key(Press::Tab, "Tab moves into the card"),
    Step::key(Press::Tab, "Tab onto Posts"),
    Step::key(Press::Tab, "Tab past the card to After closes it"),
    Step::key(Press::Tab, "Shift Tab back to @ada opens it again").shift(),
    Step::key(Press::Escape, "Escape closes it, focus stays on @ada"),
];

pub static DEF: Def<HoverCardStory> = Def {
    path: "Overlays/Hover card",
    init: || HoverCardStory {
        overlays: Overlays::new(),
        outside: 0,
        followed: 0,
        slot: Slot::default(),
    },
    view,
    poll: Some(poll),
    size: (720.0, 560.0),
    widget: "ada",
    variants: &[Variant {
        name: "Profiles",
        apply: |_| {},
        start: "before",
        script: SCRIPT,
        pattern: Some(pattern),
    }],
};
