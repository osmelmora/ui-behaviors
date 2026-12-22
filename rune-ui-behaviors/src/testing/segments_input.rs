use rune::{Key, Runtime};
use ui_behaviors::LayoutDirection;

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, all, states};

const SPIN_BUTTON: &str = "spin-button";
const JUNK: &str = "neither a date nor a time";

/// What an [`ExpectedSegment`] holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedSegmentKind {
    /// A number, shown with as many digits as the largest it takes.
    Number,
    /// A year. The checker reads it to know how many days February has.
    Year,
    /// A month, 1 to 12.
    Month,
    /// A day of the month, beside a month and a year. Its largest number is its month's last day:
    /// 31 without a month, and 29 for February without a year.
    Day,
    /// AM and PM, by the names shown for them. The letters A and P type them in any language.
    DayPeriod {
        /// What it shows for AM, its 0.
        am: String,
        /// What it shows for PM, its 1.
        pm: String,
    },
}

/// One segment of a [`SegmentsInputPattern`].
#[derive(Clone, Debug)]
pub struct ExpectedSegment {
    /// Its text field.
    pub key: String,
    /// Its accessible name.
    pub name: String,
    /// What it holds.
    pub kind: ExpectedSegmentKind,
    /// The smallest number it takes.
    pub min: u16,
    /// The largest number it takes. At least 11 for a number, and 31 for a day, which the checker
    /// cuts to its month.
    pub max: u16,
    /// What it shows at the start, "" when it's empty.
    pub text: String,
}

/// A date or a time typed in segments, between two focusable sentinels: a named group of text
/// fields with the `spinbutton` role, one for each unit. It is the APG's spinbutton, with
/// vercel's date input's rules for what moves from one segment to the next.
///
/// The group holds the segments in order, and no other node: the text between them is hidden.
/// Each segment is a Tab stop, and Left and Right move between them in the layout's direction and
/// stop at the ends. Up from a segment's largest number goes to its smallest and Down goes back,
/// and Home and End go to the two. A digit joins the one typed before it, the same digit too, and
/// focus moves on once no other digit could follow. The separator typed next doesn't skip a
/// segment, and one more moves on. Backspace empties a segment, and goes back from an empty one.
/// Text pasted that is no date and no time changes nothing. Disabled, no segment takes focus;
/// read-only, they take focus and the arrows and nothing changes.
///
/// That a separator doesn't skip a segment shows only with three of them.
///
/// The fixture shows a readout in the tree, an element named by the app's value and by nothing
/// while there is none.
///
/// After every step it reads the group's role and name, each segment's role, name, text, number,
/// range, description while empty, disabled and read-only states, and that there is a value
/// exactly when every segment is filled, another one when a segment changed.
#[derive(Clone, Debug)]
pub struct SegmentsInputPattern {
    /// The group.
    pub group_key: String,
    /// The group's accessible name.
    pub name: String,
    /// The segments in the order they're drawn. At least two.
    pub segments: Vec<ExpectedSegment>,
    /// What describes an empty segment: "Empty".
    pub empty: String,
    /// A character that ends a segment as it's typed, such as `/`.
    pub separator: char,
    /// The focusable control before the group, in tree order.
    pub before_key: String,
    /// The focusable control after the group, where Tab out of it lands.
    pub after_key: String,
    /// The direction the segments go in, which swaps Left and Right.
    pub direction: LayoutDirection,
    /// The segments read disabled, are no Tab stops, and a press focuses none.
    pub disabled: bool,
    /// The segments read read-only, take focus and the arrows, and nothing changes.
    pub read_only: bool,
    /// Named by the app's value, and by nothing without one.
    pub value_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SegmentsInputPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = Check::new(rt, p)?;
    c.expect("start")?;
    c.tab_order()?;
    if p.disabled {
        c.inert()?;
    } else if p.read_only {
        c.unchanging()?;
        c.arrows()?;
    } else {
        c.arrows()?;
        c.ends()?;
        c.twice()?;
        c.filling()?;
        c.emptying()?;
        c.pasting()?;
    }
    c.expect("the end")?;
    c.run.report.result()
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p SegmentsInputPattern,
    /// What each segment shows.
    texts: Vec<String>,
    /// A digit could follow the ones typed, so the value waits.
    typing: bool,
    /// What the segments showed and the value read when every segment was last filled.
    stood: Option<(Vec<String>, String)>,
}

impl<'a, 'p, S: 'static> Check<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p SegmentsInputPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        run.check(
            "fixture: at least two segments",
            true,
            p.segments.len() >= 2,
        )?;
        let holds = |segment: &ExpectedSegment| match segment.kind {
            ExpectedSegmentKind::DayPeriod { .. } => (segment.min, segment.max) == (0, 1),
            ExpectedSegmentKind::Month => (segment.min, segment.max) == (1, 12),
            ExpectedSegmentKind::Day => (segment.min, segment.max) == (1, 31),
            _ => segment.min <= 1 && segment.max >= 11,
        };
        run.check(
            "fixture: AM and PM are 0 and 1, a month 1 to 12, a day 1 to 31, and a number takes 11",
            true,
            p.segments.iter().all(holds),
        )?;
        let has = |kind| p.segments.iter().any(|s| s.kind == kind);
        run.check(
            "fixture: a day has a month and a year",
            true,
            !has(ExpectedSegmentKind::Day)
                || has(ExpectedSegmentKind::Month) && has(ExpectedSegmentKind::Year),
        )?;
        Ok(Check {
            run,
            p,
            texts: p.segments.iter().map(|s| s.text.clone()).collect(),
            typing: false,
            stood: None,
        })
    }

    /// What segment `i` shows for `number`.
    fn shown(&self, i: usize, number: u16) -> String {
        let segment = &self.p.segments[i];
        match &segment.kind {
            ExpectedSegmentKind::DayPeriod { am, pm } => [am, pm][usize::from(number)].clone(),
            _ => format!("{number:0width$}", width = digits(segment.max)),
        }
    }

    /// The number the text of segment `i` stands for, or `None` when there is none.
    fn number(&self, i: usize) -> Option<u16> {
        let (segment, text) = (&self.p.segments[i], &self.texts[i]);
        match &segment.kind {
            ExpectedSegmentKind::DayPeriod { am, .. } if text == am => Some(0),
            ExpectedSegmentKind::DayPeriod { pm, .. } if text == pm => Some(1),
            _ => text.parse().ok(),
        }
    }

    /// The largest number segment `i` takes now.
    fn last(&self, i: usize) -> u16 {
        if self.p.segments[i].kind != ExpectedSegmentKind::Day {
            return self.p.segments[i].max;
        }
        let number = |kind| {
            let at = self.p.segments.iter().position(|s| s.kind == kind)?;
            self.number(at)
        };
        // A year still being typed isn't known.
        let year = number(ExpectedSegmentKind::Year).filter(|_| !self.typing);
        let leap =
            |y: u16| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        match number(ExpectedSegmentKind::Month) {
            Some(4 | 6 | 9 | 11) => 30,
            Some(2) if year.is_none_or(leap) => 29,
            Some(2) => 28,
            _ => 31,
        }
    }

    fn expect(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        let p = self.p;
        let group = self.run.keyed(step, &tree, &p.group_key)?;
        let read = |node: &rune::rune_json::Value, at: &str| {
            node[at].as_str().unwrap_or_default().to_owned()
        };
        self.run.check(
            &format!("{step}: the group's role and name"),
            ("group".to_owned(), p.name.clone()),
            (read(group, "role"), read(group, "name")),
        )?;
        let nodes = all(group, |n| {
            n.get("role").is_some() && n["key"] != p.group_key.as_str()
        });
        self.run.check(
            &format!("{step}: the group holds its segments in order and no other node"),
            p.segments.iter().map(|s| s.key.clone()).collect(),
            nodes.iter().map(|n| read(n, "key")).collect::<Vec<_>>(),
        )?;
        for (i, segment) in p.segments.iter().enumerate() {
            let node = nodes[i];
            let number = |at: usize| node["range"][at].as_f64().map(|n| n as u16);
            let last = self.last(i);
            // A day past the end of its new month is cut to it.
            if segment.kind == ExpectedSegmentKind::Day && self.number(i) > Some(last) {
                self.texts[i] = self.shown(i, last);
            }
            self.run.check(
                &format!("{step}: {}'s role, name and text", segment.name),
                (
                    SPIN_BUTTON.to_owned(),
                    segment.name.clone(),
                    self.texts[i].clone(),
                ),
                (read(node, "role"), read(node, "name"), read(node, "value")),
            )?;
            self.run.check(
                &format!("{step}: {}'s number, smallest and largest", segment.name),
                (self.number(i), Some(segment.min), Some(last)),
                (number(0), number(1), number(2)),
            )?;
            self.run.check(
                &format!(
                    "{step}: {}'s empty description, disabled and read-only",
                    segment.name
                ),
                (self.texts[i].is_empty(), p.disabled, p.read_only),
                (
                    read(node, "description") == p.empty,
                    states(node).contains(&"disabled"),
                    states(node).contains(&"read-only"),
                ),
            )?;
        }
        let value = read(self.run.keyed(step, &tree, &p.value_key)?, "name");
        self.value(step, &value)
    }

    /// The app's value reads `value`.
    fn value(&mut self, step: &str, value: &str) -> Result<(), PatternError> {
        let filled = self.texts.iter().all(|text| !text.is_empty());
        self.run.check(
            &format!("{step}: there is a value when every segment is filled"),
            filled,
            !value.is_empty(),
        )?;
        if !filled || self.typing {
            return Ok(());
        }
        if let Some((texts, stood)) = &self.stood {
            self.run.check(
                &format!("{step}: another value when a segment changed"),
                *texts != self.texts,
                stood != value,
            )?;
        }
        self.stood = Some((self.texts.clone(), value.to_owned()));
        Ok(())
    }

    /// Presses `key`, then reads everything and that segment `focus` has focus.
    fn press(&mut self, step: &str, key: Key, focus: usize) -> Result<(), PatternError> {
        self.run.key(step, key, PLAIN)?;
        self.expect(step)?;
        let key = &self.p.segments[focus].key;
        self.run.focused(step, key, true)
    }

    fn enter(&mut self, i: usize) -> Result<(), PatternError> {
        let segment = &self.p.segments[i];
        let step = format!("focus {}", segment.name);
        self.run.focus(&step, &segment.key).map(drop)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let stops: Vec<&str> = match p.disabled {
            true => Vec::new(),
            false => p.segments.iter().map(|s| s.key.as_str()).collect(),
        };
        self.run.focus("focus the sentinel before", &p.before_key)?;
        for &key in stops.iter().chain([&p.after_key.as_str()]) {
            let step = format!("Tab onto {key}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, key, true)?;
        }
        for &key in stops.iter().rev().chain([&p.before_key.as_str()]) {
            let step = format!("Shift+Tab onto {key}");
            self.run.key(&step, Key::Tab, SHIFT)?;
            self.run.focused(&step, key, true)?;
        }
        self.expect("Tab through")
    }

    /// The segments are drawn first to last in the direction, and the arrows follow them.
    fn arrows(&mut self) -> Result<(), PatternError> {
        let mut drawn = Vec::new();
        for segment in &self.p.segments {
            drawn.push(self.run.point("the segments", &segment.key)?.0);
        }
        let ordered = drawn.windows(2).all(|w| match self.p.direction {
            LayoutDirection::LeftToRight => w[0] < w[1],
            LayoutDirection::RightToLeft => w[0] > w[1],
        });
        self.run
            .check("the segments are drawn in the direction", true, ordered)?;
        let (left, right) = (("Left", Key::Left), ("Right", Key::Right));
        let ((back, back_key), (on, on_key)) = match self.p.direction {
            LayoutDirection::LeftToRight => (left, right),
            LayoutDirection::RightToLeft => (right, left),
        };
        let end = self.p.segments.len() - 1;
        self.enter(0)?;
        for to in (0..=end).chain([end]) {
            let step = match to {
                0 => format!("{back} stays on the first segment"),
                _ => format!("{on} goes on and stops at the last segment"),
            };
            let key = if to == 0 { &back_key } else { &on_key };
            self.press(&step, key.clone(), to)?;
        }
        for to in (0..end).rev() {
            let step = format!("{back} goes back");
            self.press(&step, back_key.clone(), to)?;
        }
        Ok(())
    }

    fn ends(&mut self) -> Result<(), PatternError> {
        for (i, segment) in self.p.segments.iter().enumerate() {
            self.enter(i)?;
            for (label, key, to_last) in [
                ("End goes to the largest number", Key::End, true),
                ("Up from the largest goes to the smallest", Key::Up, false),
                (
                    "Down from the smallest goes to the largest",
                    Key::Down,
                    true,
                ),
                ("Home goes to the smallest number", Key::Home, false),
            ] {
                let number = if to_last { self.last(i) } else { segment.min };
                self.texts[i] = self.shown(i, number);
                self.press(&format!("{label} in {}", segment.name), key, i)?;
            }
        }
        Ok(())
    }

    /// The numbers, each with its place and name.
    fn numbers(&self) -> Vec<(usize, &'p str)> {
        let segments = self.p.segments.iter().enumerate();
        segments
            .filter(|(_, s)| !matches!(s.kind, ExpectedSegmentKind::DayPeriod { .. }))
            .map(|(i, s)| (i, s.name.as_str()))
            .collect()
    }

    fn twice(&mut self) -> Result<(), PatternError> {
        let end = self.p.segments.len() - 1;
        for (i, name) in self.numbers() {
            self.enter(i)?;
            let step = format!("1 typed twice in {name} is 11");
            self.run.key(&step, text('1'), PLAIN)?;
            self.texts[i] = "11".to_owned();
            // A year takes two digits more.
            self.typing = digits(self.p.segments[i].max) > 2;
            let to = if self.typing { i } else { end.min(i + 1) };
            self.press(&step, text('1'), to)?;

            let step = format!("focus leaves {name} and 11 stands");
            self.run.focus(&step, &self.p.before_key)?;
            self.typing = false;
            self.texts[i] = self.shown(i, 11);
            self.expect(&step)?;
        }
        Ok(())
    }

    fn filling(&mut self) -> Result<(), PatternError> {
        let end = self.p.segments.len() - 1;
        for (i, name) in self.numbers() {
            self.enter(i)?;
            let last = self.last(i);
            let number = last.to_string();
            let step = format!("typing {number} in {name}");
            let (done, first) = number.split_at(number.len() - 1);
            for digit in done.chars() {
                self.run.key(&step, text(digit), PLAIN)?;
                let key = &self.p.segments[i].key;
                self.run.focused(&step, key, true)?;
            }
            self.texts[i] = self.shown(i, last);
            let next = end.min(i + 1);
            let digit = first.chars().next().unwrap_or_default();
            self.press(&format!("{step} moves on"), text(digit), next)?;
            let separator = text(self.p.separator);
            let step = format!("the separator after {name} stays in the segment it moved to");
            self.press(&step, separator.clone(), next)?;
            let step = format!("one more separator after {name} moves on");
            self.press(&step, separator, end.min(next + 1))?;
        }
        for (i, segment) in self.p.segments.iter().enumerate() {
            let ExpectedSegmentKind::DayPeriod { am, pm } = &segment.kind else {
                continue;
            };
            for (letter, name) in [('p', pm), ('a', am)] {
                self.enter(i)?;
                self.texts[i] = name.clone();
                let step = format!("typing {letter} in {} moves on", segment.name);
                self.press(&step, text(letter), end.min(i + 1))?;
            }
        }
        Ok(())
    }

    fn emptying(&mut self) -> Result<(), PatternError> {
        self.enter(1)?;
        self.texts[1] = String::new();
        self.press("Backspace empties a segment", Key::Backspace, 1)?;
        let step = "Backspace in an empty segment goes back and empties nothing";
        self.press(step, Key::Backspace, 0)?;
        self.enter(1)?;
        self.texts[1] = self.shown(1, self.last(1));
        self.press("End fills an empty segment", Key::End, 1)
    }

    fn pasting(&mut self) -> Result<(), PatternError> {
        let step = "a paste of no date and no time changes nothing";
        self.run.rt.paste(JUNK);
        self.run.rt.frame(FRAME);
        self.expect(step)?;
        self.run.focused(step, &self.p.segments[1].key, true)
    }

    fn inert(&mut self) -> Result<(), PatternError> {
        for segment in &self.p.segments {
            let step = format!("a press on {} of a disabled input", segment.name);
            self.run.click(&step, &segment.key)?;
            let keys = self.p.segments.iter().map(|s| s.key.as_str());
            let focused = self.run.rt.elements().into_iter().filter(|e| e.focused);
            let focused: Vec<_> = focused.filter_map(|e| e.key).collect();
            let inside = keys.filter(|&key| focused.iter().any(|on| on == key));
            self.run
                .check(&format!("{step} focuses no segment"), 0, inside.count())?;
        }
        Ok(())
    }

    fn unchanging(&mut self) -> Result<(), PatternError> {
        self.enter(0)?;
        for (label, key) in [
            ("Up", Key::Up),
            ("Down", Key::Down),
            ("Home", Key::Home),
            ("End", Key::End),
            ("1", text('1')),
            ("p", text('p')),
            ("Delete", Key::Delete),
            ("Backspace", Key::Backspace),
        ] {
            self.press(&format!("{label} in a read-only input"), key, 0)?;
        }
        Ok(())
    }
}

fn text(c: char) -> Key {
    Key::Text(c.to_string())
}

fn digits(number: u16) -> usize {
    number.to_string().len()
}
