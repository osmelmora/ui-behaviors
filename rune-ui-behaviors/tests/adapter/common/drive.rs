use rune::rune_json::Value;
use rune::{AccessibilityLink, Key, KeyEvent, Mods, PhysicalInput, Runtime};

pub const FRAME: f64 = 1.0 / 60.0;
/// Rune's floor between two timer polls (`window::TIMER_FRAME`), which also paces the
/// sub-steps a long headless frame takes for its wakes.
pub const TIMER_FRAME: f64 = 0.016_667;

pub const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};

pub fn key<S: 'static>(rt: &mut Runtime<S>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    frames_for_a_resent_tab_and_the_poll_after_a_focus_move(rt);
}

pub fn frames_for_a_resent_tab_and_the_poll_after_a_focus_move<S: 'static>(rt: &mut Runtime<S>) {
    rt.frame(FRAME);
    rt.frame(FRAME);
}

/// What a real window does with `input`: the frame that brings it, whose poll runs before the
/// input, then only the frames a wake asks for by the time they'd draw. A rule `poll` runs
/// after a focus move shows here only if something asked for that poll. [`key`] draws a second
/// frame either way.
pub fn resting<S: 'static>(rt: &mut Runtime<S>, input: impl FnOnce(&mut Runtime<S>)) {
    input(rt);
    rt.frame(FRAME);
    for _ in 0..8 {
        let mut now = 0.0;
        rt.update(|_, tx| now = tx.clock());
        match rt.wake_deadline() {
            Some(due) if due <= now + FRAME => {
                rt.frame(FRAME);
            }
            _ => break,
        }
    }
}

pub fn resting_key<S: 'static>(rt: &mut Runtime<S>, key: Key, mods: Mods) {
    resting(rt, |rt| rt.key(KeyEvent { key, mods }));
}

pub fn plain<S: 'static>(rt: &mut Runtime<S>, k: Key) {
    key(rt, k, Mods::default());
}

pub fn space<S: 'static>(rt: &mut Runtime<S>) {
    plain(rt, Key::Text(" ".into()));
}

pub fn typed<S: 'static>(rt: &mut Runtime<S>, text: &str) {
    plain(rt, Key::Text(text.into()));
}

/// Caps Lock turned on or off with no other key, as every one of Rune's hosts sends it: the lock
/// state, then the modifiers held.
pub fn caps_lock<S: 'static>(rt: &mut Runtime<S>, on: bool) {
    rt.set_key_modifier_state(rt.key_modifier_state().with_caps_lock(on));
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    rt.frame(FRAME);
    rt.frame(FRAME);
}

pub fn focus<S: 'static>(rt: &mut Runtime<S>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
    rt.frame(FRAME);
}

pub fn focused<S: 'static>(rt: &Runtime<S>) -> String {
    rt.elements()
        .into_iter()
        .filter(|e| e.focused)
        .map(|e| {
            let ring = if e.focus_visible { "(ring)" } else { "" };
            format!("{}{ring}", e.key.unwrap_or_default())
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn rect<S: 'static>(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

pub fn center<S: 'static>(rt: &Runtime<S>, key: &str) -> (f32, f32) {
    let r = rect(rt, key);
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

pub fn hover<S: 'static>(rt: &mut Runtime<S>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
}

/// How far the wheel scrolled the rows of `surface`, read off `first_row`, after a wheel
/// over the middle of `surface`.
pub fn wheel_scrolls<S: 'static>(rt: &mut Runtime<S>, surface: &str, first_row: &str) -> f32 {
    let before = rect(rt, first_row)[1];
    let (x, y) = center(rt, surface);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.wheel(x, y, -200.0);
    for _ in 0..10 {
        rt.frame(FRAME);
    }
    before - rect(rt, first_row)[1]
}

pub fn click<S: 'static>(rt: &mut Runtime<S>, key: &str) {
    hover(rt, key);
    let (x, y) = center(rt, key);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
}

pub fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, key))
}

pub fn named<'a>(v: &'a Value, name: &str) -> Vec<&'a Value> {
    let children = v["children"].as_array().into_iter().flatten();
    let mut found: Vec<&Value> = children.flat_map(|c| named(c, name)).collect();
    if v["name"] == name {
        found.insert(0, v);
    }
    found
}

pub fn drawn<S: 'static>(rt: &Runtime<S>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|e| e.key.as_deref() == Some(key) && !e.exiting && e.rect[3] > 0.0)
}

pub fn node<S: 'static>(rt: &Runtime<S>, key: &str) -> Value {
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no node keyed {key}"))
        .clone()
}

pub fn has<S: 'static>(rt: &Runtime<S>, key: &str) -> bool {
    find(&rt.accessibility_json(), key).is_some()
}

pub fn states(v: &Value) -> Vec<&str> {
    v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

pub fn button(key: &str) -> rune::El {
    rune::el()
        .key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(120.0, 24.0)
}

pub fn mounted<S: 'static>(rt: &Runtime<S>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

const FRAMES_FOR_A_FOCUS_MOVE_POLL_MAKES_IN_STEPS: usize = 3;

pub fn settle<S: 'static>(rt: &mut Runtime<S>) {
    for _ in 0..FRAMES_FOR_A_FOCUS_MOVE_POLL_MAKES_IN_STEPS {
        rt.frame(FRAME);
    }
}

/// A screen reader that listens from now on, for [`read_out`].
pub fn listening<S: 'static>(rt: &mut Runtime<S>) -> AccessibilityLink {
    let mut link = AccessibilityLink::new();
    link.activate();
    assert!(link.service(rt, "Window").is_some());
    link
}

/// What the window's announcer reads the listening `link`, in turn, until it has nothing new.
/// Rune reads every announcement, one per tree update it sends.
pub fn read_out<S: 'static>(rt: &mut Runtime<S>, link: &mut AccessibilityLink) -> Vec<String> {
    use rune::rune_a11y::Role;
    std::iter::from_fn(|| {
        let update = link.service(rt, "Window")?;
        let mut nodes = update.nodes.iter().map(|(_, node)| node);
        let node = nodes.find(|node| node.role() == Role::Status && node.author_id().is_none())?;
        Some(
            node.label()
                .unwrap_or("")
                .trim_end_matches('\u{200B}')
                .to_owned(),
        )
    })
    .collect()
}
