use std::time::Duration;

use rune::{Cx, El, KeyEvent, LiveRegion, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{ExpectedToast, ExpectedToastButton, Pattern, ToasterPattern};
use rune_ui_behaviors::{Layer, ToastButton, Toaster, ToasterState, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::toast::{Action, Config, Kind, Lifetime, Options, Reason};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct ToastStory {
    overlays: Overlays,
    toasts: ToasterState<Message>,
    actions: usize,
    dismissals: Vec<Reason>,
    slot: Slot,
}

staged!(ToastStory);

const TOAST_WINDOW: Window<ToastStory> = window!(ToastStory => overlays);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Message {
    Event,
    Copied,
    Photo,
    Report,
}

const MESSAGES: [Message; 4] = [
    Message::Event,
    Message::Copied,
    Message::Photo,
    Message::Report,
];

impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.slug())
    }
}

impl Message {
    fn slug(self) -> &'static str {
        match self {
            Message::Event => "event",
            Message::Copied => "copied",
            Message::Photo => "photo",
            Message::Report => "report",
        }
    }

    fn trigger_label(self) -> &'static str {
        match self {
            Message::Event => "Create event",
            Message::Copied => "Copy link",
            Message::Photo => "Upload photo",
            Message::Report => "Upload report",
        }
    }

    fn trigger_key(self) -> String {
        format!("show-{}", self.slug())
    }

    fn options(self) -> Options {
        match self {
            Message::Event => Options::new("Event created")
                .description("Friday at 10:00 AM")
                .lifetime(Lifetime::For(Duration::from_secs(4)))
                .action(Action::new("Undo"))
                .cancel("Dismiss"),
            Message::Copied => {
                Options::new("Link copied").lifetime(Lifetime::For(Duration::from_millis(3500)))
            }
            Message::Photo => Options::new("Couldn't upload photo.")
                .description("Check your connection.")
                .kind(Kind::Error)
                .action(Action {
                    label: "Retry".into(),
                    dismisses: false,
                })
                .cancel("Dismiss"),
            Message::Report => Options {
                dismissible: Some(false),
                ..Options::new("Uploading report.pdf")
                    .kind(Kind::Loading)
                    .cancel("Cancel")
            },
        }
    }
}

fn wiring() -> Toaster<ToastStory, Message> {
    Toaster::new("toasts", TOAST_WINDOW, lens!(ToastStory => toasts))
        .on_action(|s: &mut ToastStory, _: &Message, _: &mut Tx| s.actions += 1)
        .on_dismiss(|s: &mut ToastStory, _, reason, _: &mut Tx| s.dismissals.push(reason))
}

/// What the app heard, for the pattern's check: a status named by `name`, drawn as nothing. It
/// is not live, so a reader hears only the toasts, as in vercel's story.
fn heard(key: &'static str, name: String) -> El {
    (el().key(key).role("status").label(name).size(1.0, 1.0)).live_region(LiveRegion::Off)
}

fn toaster(p: Pal) -> Toaster<ToastStory, Message> {
    wiring()
        .region(|_, _| {
            col()
                .pin(None, None, Some(24.0), Some(24.0))
                .w(280.0)
                .gap(8.0)
        })
        .toast(move |_, view, parts| {
            let ink = match view.toast.kind() {
                Kind::Error => p.text,
                _ => p.muted,
            };
            look::surface(p)
                .w(280.0)
                .padding(12.0)
                .gap(6.0)
                .focus_ring(2.0, 2.0, p.accent)
                .child(parts.title.font(look::STRONG).color(p.text))
                .children(parts.description.map(|d| d.font(look::SMALL).color(ink)))
                .child(row().gap(8.0).children(parts.action).children(parts.close))
        })
        .button(move |_, part, label| {
            let button = look::button(p, label).h(26.0);
            match part {
                ToastButton::Action => button.fill(p.sunken),
                _ => button,
            }
        })
}

fn show(message: Message) -> impl Fn(&mut ToastStory, &mut Tx) + 'static {
    move |s: &mut ToastStory, tx: &mut Tx| wiring().add(s, message, message.options(), tx)
}

fn toast_view(s: &ToastStory, cx: &mut Cx<ToastStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(TOAST_WINDOW, s);
    let buttons = MESSAGES.map(|message| {
        look::button(p, message.trigger_label())
            .key(message.trigger_key())
            .role("button")
            .label(message.trigger_label())
            .focusable(true)
            .on_key(|_: &mut ToastStory, _: &KeyEvent, _: &mut Tx| false)
            .on_press_tx(show(message))
    });
    let page = look::page(p, "Toast", "Each button shows a toast in the corner. Hover the toasts or Tab into them to hold their time. Escape closes the focused one.")
        .child(row().gap(10.0).children(buttons))
        .child(col().key("away").w(240.0).h(60.0).child(look::caption(p, "Nothing here.")))
        .child(heard("actions", s.actions.to_string()))
        .child(heard("dismissals", reasons(&s.dismissals)));
    toaster(p).view(s, &mut layer);
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn reasons(dismissals: &[Reason]) -> String {
    let names: Vec<String> = dismissals.iter().map(|r| format!("{r:?}")).collect();
    names.join(" ")
}

fn toast_poll(s: &mut ToastStory, now: f64, tx: &mut Tx) -> bool {
    TOAST_WINDOW.poll_with(s, now, tx, &[&|s, now, tx| wiring().poll(s, now, tx)])
}

fn expected(message: Message) -> ExpectedToast {
    let options = message.options();
    let key = format!("toasts/toast/{message}");
    let button = |part: &str, name: &str, closes: bool| ExpectedToastButton {
        key: format!("{key}/{part}"),
        name: name.into(),
        closes,
    };
    ExpectedToast {
        trigger_key: message.trigger_key(),
        title: options.title.clone().unwrap_or_default(),
        description: options.description.clone(),
        assertive: options.kind == Some(Kind::Error),
        lifetime: match options.lifetime {
            Some(Lifetime::For(duration)) => Some(duration.as_secs_f64()),
            Some(Lifetime::UntilDismissed) => None,
            None if options.kind == Some(Kind::Loading) => None,
            None => Some(5.0),
        },
        dismissible: options.dismissible.unwrap_or(true),
        action: (options.action.as_ref()).map(|a| button("action", &a.label, a.dismisses)),
        close: (options.cancel.as_deref()).map(|label| button("close", label, true)),
        key,
    }
}

fn toast_pattern(_: &ToastStory) -> Pattern {
    Pattern::Toaster(Box::new(ToasterPattern {
        region_key: "toasts".into(),
        region_name: "Notifications".into(),
        max_visible: 3,
        toasts: MESSAGES.map(expected).into(),
        away_key: "away".into(),
        actions_key: "actions".into(),
        dismissals_key: "dismissals".into(),
    }))
}

const TOAST_SCRIPT: &[Step] = &[
    Step::key(Press::Space, "Space shows an error, read at once"),
    Step::key(Press::Tab, "Tab to Upload report"),
    Step::key(
        Press::Space,
        "Space shows an upload that stays until cancelled",
    ),
    Step::key(Press::Tab, "Tab into the toasts, on the newest"),
    Step::key(Press::Tab, "Tab to its Cancel button"),
    Step::key(
        Press::Space,
        "Space cancels it, focus goes to the next toast",
    ),
    Step::key(Press::Escape, "Escape closes the error, focus goes back"),
];

pub static DEF: Def<ToastStory> = Def {
    path: "Overlays/Toast",
    init: || ToastStory {
        overlays: Overlays::new(),
        toasts: ToasterState::new(Config::default()),
        actions: 0,
        dismissals: Vec::new(),
        slot: Slot::default(),
    },
    view: toast_view,
    poll: Some(toast_poll),
    size: (760.0, 560.0),
    widget: "toasts",
    variants: &[Variant {
        name: "Stack",
        apply: |_| {},
        start: "show-photo",
        script: TOAST_SCRIPT,
        pattern: Some(toast_pattern),
    }],
};
