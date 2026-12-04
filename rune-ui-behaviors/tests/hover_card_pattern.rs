use rune::{Cx, El, Env, HasPopup, KeyEvent, Runtime, Transition, Tx, col, el, text};
use rune_ui_behaviors::testing::{HoverCardPattern, Pattern, PatternError, check_pattern};
use rune_ui_behaviors::{HoverCard, Layer, Window, window};
use ui_behaviors::Overlays;

const WINDOW: Window<App> = window!(App => overlays);

#[derive(Clone, Copy, PartialEq)]
enum Break {
    Nothing,
    SeparateCards,
    PopupOnTheLink,
    DialogCard,
    NamedCard,
    EnterOnTheLinkIgnored,
}

struct App {
    overlays: Overlays,
    outside: usize,
    followed: usize,
    breaks: Break,
}

fn link(name: &str, breaks: Break) -> El {
    let link = el()
        .role("link")
        .label(name)
        .size(80.0, 20.0)
        .on_press(|s: &mut App| s.followed += 1);
    match breaks {
        Break::EnterOnTheLinkIgnored => link,
        _ => link.press_on_return(),
    }
}

fn button(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(120.0, 24.0)
}

fn counter(key: &str, count: usize) -> El {
    button(key).label(count.to_string())
}

fn card(name: &'static str, breaks: Break) -> HoverCard<App> {
    let card = HoverCard::new(name, WINDOW).transition(Transition::none());
    match breaks {
        Break::DialogCard => card.surface(|_| col().size(240.0, 90.0).role("dialog")),
        Break::NamedCard => card.surface(|_| col().size(240.0, 90.0).label("Profile")),
        _ => card.surface(|_| col().size(240.0, 90.0)),
    }
}

fn profile(inner: &Layer<App>, words: &'static str) -> El {
    col()
        .child(text(words))
        .child(button(&inner.key("profile")))
        .child(button(&inner.key("posts")))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let first = match s.breaks {
        Break::PopupOnTheLink => link("@ada", s.breaks).has_popup(HasPopup::Dialog),
        _ => link("@ada", s.breaks),
    };
    let profile_card = card("profile", s.breaks);
    let ada = profile_card.view(s, cx, &mut layer, "ada", first, |_, _, inner| {
        profile(inner, "Ada Lovelace wrote the first program.")
    });
    let second = match s.breaks {
        Break::SeparateCards => card("reviewer", s.breaks),
        _ => profile_card,
    };
    let grace = second.view(
        s,
        cx,
        &mut layer,
        "grace",
        link("@grace", s.breaks),
        |_, _, inner| profile(inner, "Grace Hopper wrote the first compiler."),
    );
    let page = col()
        .gap(12.0)
        .pl(160.0)
        .child(counter("outside", s.outside).on_press(|s: &mut App| s.outside += 1))
        .child(
            el().key("followed")
                .role("status")
                .label(s.followed.to_string()),
        )
        .child(button("before"))
        .child(ada)
        .child(el().size(10.0, 110.0))
        .child(button("after"))
        .child(el().size(10.0, 60.0))
        .child(grace)
        .child(el().size(10.0, 110.0))
        .child(el().key("away").size(120.0, 40.0));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn runtime(breaks: Break) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        outside: 0,
        followed: 0,
        breaks,
    };
    let mut rt = Runtime::new(app, view, (560.0, 640.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn pattern() -> HoverCardPattern {
    HoverCardPattern {
        trigger_key: "ada".into(),
        trigger_name: "@ada".into(),
        second_trigger_key: "grace".into(),
        second_trigger_name: "@grace".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        text: "Ada Lovelace wrote the first program.".into(),
        second_text: "Grace Hopper wrote the first compiler.".into(),
        stops: vec!["ada/profile".into(), "ada/posts".into()],
        away_key: "away".into(),
        outside_key: "outside".into(),
        followed_key: "followed".into(),
        delay: 0.6,
        close_delay: 0.3,
    }
}

fn failed_step(result: Result<impl std::fmt::Debug, PatternError>) -> String {
    match result {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("expected an assertion to fail: {other:?}"),
    }
}

#[test]
fn a_shared_hover_card_passes_the_hover_card_pattern() {
    let mut rt = runtime(Break::Nothing);
    let report = match check_pattern(&mut rt, Pattern::HoverCard(pattern())) {
        Ok(report) => report,
        other => panic!("expected a full pass: {other:?}"),
    };
    assert!(report.assertions > 1000, "{} assertions", report.assertions);
}

#[test]
fn a_second_link_with_a_card_of_its_own_fails_the_move_to_it() {
    let mut rt = runtime(Break::SeparateCards);
    let step = failed_step(check_pattern(&mut rt, Pattern::HoverCard(pattern())));
    assert!(step.starts_with("the second trigger"), "{step}");
}

#[test]
fn a_link_that_says_it_opens_a_popup_fails_at_rest() {
    let mut rt = runtime(Break::PopupOnTheLink);
    let step = failed_step(check_pattern(&mut rt, Pattern::HoverCard(pattern())));
    assert_eq!(step, "at rest on the stop before: ada's hasPopup");
}

#[test]
fn a_card_that_reads_as_a_dialog_fails_once_it_shows() {
    let mut rt = runtime(Break::DialogCard);
    let step = failed_step(check_pattern(&mut rt, Pattern::HoverCard(pattern())));
    assert_eq!(step, "after the delay, focus stays: the card's role");
}

#[test]
fn a_card_with_a_name_fails_once_it_shows() {
    let mut rt = runtime(Break::NamedCard);
    let step = failed_step(check_pattern(&mut rt, Pattern::HoverCard(pattern())));
    assert_eq!(step, "after the delay, focus stays: the card's name");
}

#[test]
fn a_link_that_ignores_enter_fails_to_follow() {
    let mut rt = runtime(Break::EnterOnTheLinkIgnored);
    let step = failed_step(check_pattern(&mut rt, Pattern::HoverCard(pattern())));
    assert_eq!(step, "Enter runs the trigger's own press");
}
