use crate::overlay::Within;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Waiting {
    pub(crate) trigger: &'static str,
    pub(crate) within: Within,
    pub(crate) due: f64,
}

impl Waiting {
    pub(crate) fn new(trigger: &'static str, within: Within, now: f64, delay: f64) -> Self {
        Waiting {
            trigger,
            within,
            due: now + delay,
        }
    }

    pub(crate) fn is_due(self, now: f64) -> bool {
        now >= self.due
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) pointer_on_trigger: bool,
    pub(crate) pointer_on_content: bool,
    pub(crate) focus: bool,
}

impl Held {
    pub(crate) fn any(self) -> bool {
        self.pointer_on_trigger || self.pointer_on_content || self.focus
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hold {
    held: Held,
    hides_at: Option<f64>,
}

impl Hold {
    pub(crate) fn new(held: Held) -> Self {
        Hold {
            held,
            hides_at: None,
        }
    }

    pub(crate) fn held(self) -> Held {
        self.held
    }

    pub(crate) fn set(&mut self, change: impl FnOnce(&mut Held), now: f64, grace: f64) {
        change(&mut self.held);
        self.hides_at = match (self.held.any(), self.hides_at) {
            (true, _) => None,
            (false, None) => Some(now + grace),
            (false, hides_at) => hides_at,
        };
    }

    pub(crate) fn hides_at(self) -> Option<f64> {
        self.hides_at
    }

    pub(crate) fn is_due(self, now: f64) -> bool {
        self.hides_at.is_some_and(|due| now >= due)
    }
}
