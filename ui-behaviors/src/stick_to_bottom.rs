//! A log that stays scrolled to its end as it grows: a chat streaming a reply, a build log, a
//! terminal. While the reader is at the end, the log follows new content. Once they scroll up it
//! stops, so they can read, and says whether content arrived below them. Scrolling back to the
//! end, or [`StickToBottom::scroll_to_bottom`], follows again.
//!
//! The host measures its scroller in points ([`Metrics`]) and reports each change to it: the
//! content or the scroller changing size ([`StickToBottom::resized`]), the offset moving
//! ([`StickToBottom::scrolled`]), and the user starting a move toward the top
//! ([`StickToBottom::intent`], [`StickToBottom::on_key`]). Each call returns an [`Outcome`]:
//! where the host scrolls, and whether [`StickToBottom::status`] changed. A scroll the machine
//! asked for reads as its own when the host reports it, so it never lets go of the end.
//!
//! The log counts as at its end while the content's end is at most [`Options::threshold`]
//! points below the scroller's bottom. A scroll up of more than a point that ends away from the
//! end lets go. A wheel turned up, or Up, Page Up or Home reaching the scroller, lets go at once,
//! before its scroll lands. A scroll that ends at the end follows again, so a key whose scroll
//! lands within the threshold follows again too. While the log doesn't follow, the rows in view
//! keep their place when rows above them are added, removed or resized, and content that grows
//! below them is unseen until the log is at its end.
//!
//! Every call costs O(1).
//!
//! Ported from vercel's `createStickToBottom`
//! (`packages/core/src/foundation/lists/stick-to-bottom.ts`) and its changesets. These choices
//! differ:
//!
//! - Vercel watches the scroller in the DOM: its scroll events, a `ResizeObserver` on it and its
//!   children, and a `MutationObserver` for children that come and go. Here the host reports
//!   each change.
//! - Vercel finds the first row in view, unwrapping wrappers of one child, and measures how far
//!   it moved. Here the host passes that distance to [`StickToBottom::resized`]. A host whose own
//!   scroll anchoring already moved the offset, as Rune's `El::scroll_anchor` does, passes the
//!   offset's change, and the machine then asks for a scroll only to round the offset to a whole
//!   point, as vercel's `Math.round` does. So the machine always keeps the rows still from the
//!   offset it last saw, where vercel starts from the browser's current one unless the browser
//!   clamped it. The two agree wherever the browser didn't move the offset on its own.
//! - [`StickToBottom::connect`] is vercel's `connect` followed by the first size report its
//!   `ResizeObserver` delivers, so it already says whether the log is at its end.
//! - Vercel reads the live scroller in `prepend` and `scrollToBottom`. Here they use the metrics
//!   last reported.
//! - Vercel's `scrolled` can call `onChange` twice for one scroll. Here each call returns one
//!   [`Outcome`] for its whole change, and vercel's `subscribe` is the host's to build on it.
//! - Vercel's `isEditing` and `defaultPrevented` checks, which keep a key that a field or a widget
//!   inside the scroller uses from letting go, are the host's: it passes on only the keys that
//!   reach the scroller.
//! - Vercel scrolls smoothly with `scrollTo({ behavior: "smooth" })`. Here
//!   [`Scroll::End`] says whether to glide, and the host glides as its toolkit does.
//! - A negative or NaN threshold counts as 0.

use crate::KeyName;

/// Where a log stands, as vercel's `StickToBottomState`.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// New content scrolls into view.
    pub following: bool,
    /// The end is in view now, within [`Options::threshold`].
    pub at_bottom: bool,
    /// Content arrived below while the log didn't follow. Clears at the end.
    pub unseen: bool,
}

/// The scroller as the host measured it, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// How far the content is scrolled up from its top: the DOM's `scrollTop`.
    pub offset: f64,
    /// The content's height: the DOM's `scrollHeight`.
    pub content: f64,
    /// The scroller's own height: the DOM's `clientHeight`.
    pub viewport: f64,
}

impl Metrics {
    fn distance(self) -> f64 {
        self.content - self.viewport - self.offset
    }

    fn end(self) -> f64 {
        (self.content - self.viewport).max(0.0)
    }
}

/// How a [`StickToBottom`] follows, as vercel's `StickToBottomOptions`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// How far above the end, in points, still counts as at the end. Vercel's default is 24.
    pub threshold: f64,
    /// Whether the log follows from the start. Vercel's default is `true`.
    pub initial: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            threshold: 24.0,
            initial: true,
        }
    }
}

/// Where the host scrolls the scroller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    /// To the end of the content, gliding there when `smooth`.
    End {
        /// Glide rather than jump.
        smooth: bool,
    },
    /// To this offset, in points from the content's top, at once. The host clamps it to the
    /// content.
    To(f64),
}

/// What the host does after a call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    /// Where to scroll, if anywhere.
    pub scroll: Option<Scroll>,
    /// [`StickToBottom::status`] changed: the host tells the app.
    pub changed: bool,
}

impl Outcome {
    const NONE: Outcome = Outcome {
        scroll: None,
        changed: false,
    };
}

/// A move the user started on the scroller, which the host reports before the scroll lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    /// A wheel turned toward the top, or a key that scrolls toward the top. It lets go at once.
    Up,
    /// A touch moved on the scroller, either way. It lets go of nothing by itself: the scroll it
    /// makes counts as the user's.
    Touch,
}

/// The state of one log's scroller. See the [module docs](self).
#[derive(Clone, Debug, PartialEq)]
pub struct StickToBottom {
    status: Status,
    threshold: f64,
    seen: Option<Metrics>,
    requested_offset: Option<f64>,
    kept_distance: Option<f64>,
}

fn round_half_up(x: f64) -> f64 {
    (x + 0.5).floor()
}

impl StickToBottom {
    /// A log not yet connected to its scroller, following unless `options.initial` is false.
    pub fn new(options: Options) -> Self {
        StickToBottom {
            status: Status {
                following: options.initial,
                at_bottom: true,
                unseen: false,
            },
            threshold: options.threshold.max(0.0),
            seen: None,
            requested_offset: None,
            kept_distance: None,
        }
    }

    /// Where the log stands now.
    pub fn status(&self) -> Status {
        self.status
    }

    /// Starts following the scroller the host measured as `now`. A log that follows asks to
    /// jump to the end. The status then says whether the end is in view.
    pub fn connect(&mut self, now: Metrics) -> Outcome {
        let mut scroll = None;
        let offset = if self.status.following {
            scroll = Some(self.end_scroll(now, false));
            now.end()
        } else {
            now.offset
        };
        let seen = Metrics { offset, ..now };
        self.seen = Some(seen);
        let at_bottom = self.at_bottom(seen.distance());
        let changed = self.set(Status {
            at_bottom,
            ..self.status
        });
        Outcome { scroll, changed }
    }

    /// Stops following the scroller until the next [`StickToBottom::connect`]. The status stays
    /// as it is.
    pub fn disconnect(&mut self) {
        self.seen = None;
    }

    /// The content or the scroller changed size, and the scroller now measures `now`. `moved`
    /// is how far down the rows in view moved in the content, in points, negative for up: the
    /// height of rows added above them, less the height of rows removed above them. A host
    /// whose own scroll anchoring already moved the offset passes that change of the offset.
    ///
    /// After [`StickToBottom::prepend`], the first change of the content's height keeps the
    /// distance from the end. Otherwise a log that follows jumps to the end, and one that doesn't
    /// keeps the rows in view still: it scrolls to `moved` from where it was, rounded half up to
    /// a whole point as vercel does, unless the host is already there. After a `moved` of a point
    /// or more, a report of that offset is the machine's own scroll, so a browser that clamped
    /// the offset there first doesn't make the log follow. Content that grew by more than `moved`
    /// grew below the rows in view, and is unseen.
    pub fn resized(&mut self, now: Metrics, moved: f64) -> Outcome {
        let Some(seen) = self.seen else {
            return Outcome::NONE;
        };
        let mut scroll = None;
        let mut unseen = false;
        let offset = match self.kept_distance {
            Some(distance) if now.content != seen.content => {
                self.kept_distance = None;
                let target = round_half_up(now.content - now.viewport - distance);
                self.requested_offset = Some(target);
                scroll = Some(Scroll::To(target));
                target.clamp(0.0, now.end())
            }
            _ if self.status.following => {
                scroll = Some(self.end_scroll(now, false));
                now.end()
            }
            _ => {
                unseen = now.content - moved > seen.content;
                let target = round_half_up(seen.offset + moved);
                if moved.abs() >= 1.0 {
                    self.requested_offset = Some(target);
                }
                if moved.abs() >= 1.0 && target != now.offset {
                    scroll = Some(Scroll::To(target));
                    target.clamp(0.0, now.end())
                } else {
                    now.offset
                }
            }
        };
        let seen = Metrics { offset, ..now };
        self.seen = Some(seen);
        let at_bottom = self.at_bottom(seen.distance());
        let changed = self.set(Status {
            at_bottom,
            unseen: self.status.unseen || unseen,
            ..self.status
        });
        Outcome { scroll, changed }
    }

    /// The offset moved, and the scroller now measures `now`. A move the machine asked for is its
    /// own. Otherwise a move up of more than a point that ends away from the end lets go, and a
    /// move that ends at the end follows.
    pub fn scrolled(&mut self, now: Metrics) -> Outcome {
        let Some(seen) = self.seen else {
            return Outcome::NONE;
        };
        let at_bottom = self.at_bottom(now.distance());
        let mut following = self.status.following;
        if self
            .requested_offset
            .is_some_and(|requested| (now.offset - requested).abs() <= 1.0)
        {
            if at_bottom {
                self.requested_offset = None;
            }
        } else if now.offset < seen.offset - 1.0 && !at_bottom {
            following = false;
        } else if at_bottom {
            following = true;
        }
        self.seen = Some(Metrics {
            offset: now.offset,
            viewport: now.viewport,
            ..seen
        });
        let changed = self.set(Status {
            following,
            at_bottom,
            ..self.status
        });
        Outcome {
            scroll: None,
            changed,
        }
    }

    /// The user started a move on the scroller, before it scrolls. On a scroller whose content
    /// overflows it, the next scroll counts as the user's, and [`Intent::Up`] lets go at once.
    pub fn intent(&mut self, intent: Intent) -> Outcome {
        let Some(seen) = self.seen else {
            return Outcome::NONE;
        };
        if seen.content <= seen.viewport {
            return Outcome::NONE;
        }
        self.requested_offset = None;
        let changed = match intent {
            Intent::Up => self.set(Status {
                following: false,
                ..self.status
            }),
            Intent::Touch => false,
        };
        Outcome {
            scroll: None,
            changed,
        }
    }

    /// A key reached the scroller with nothing inside it using the key. Up, Page Up and Home
    /// scroll toward the top, so they are an [`Intent::Up`]. Every other key does nothing.
    pub fn on_key(&mut self, key: KeyName<'_>) -> Outcome {
        match key {
            KeyName::Up | KeyName::PageUp | KeyName::Home => self.intent(Intent::Up),
            _ => Outcome::NONE,
        }
    }

    /// Follows again, and on a connected scroller asks to scroll to the end, gliding when
    /// `smooth`: a "Jump to latest" button.
    pub fn scroll_to_bottom(&mut self, smooth: bool) -> Outcome {
        let changed = self.set(Status {
            following: true,
            ..self.status
        });
        let scroll = self.seen.map(|seen| self.end_scroll(seen, smooth));
        Outcome { scroll, changed }
    }

    /// Stops following, as if the reader scrolled up.
    pub fn release(&mut self) -> Outcome {
        let changed = self.set(Status {
            following: false,
            ..self.status
        });
        Outcome {
            scroll: None,
            changed,
        }
    }

    /// Keeps the distance from the end through the next change of the content's height. Rows
    /// added above keep their place without it. Call it right before adding content whose rows
    /// the host can't track, such as one block that grows at its top, or right after, before the
    /// host reports the change.
    pub fn prepend(&mut self) {
        if let Some(seen) = self.seen {
            self.kept_distance = Some(seen.distance());
        }
    }

    fn at_bottom(&self, distance: f64) -> bool {
        distance <= self.threshold
    }

    fn end_scroll(&mut self, now: Metrics, smooth: bool) -> Scroll {
        self.requested_offset = Some(round_half_up(now.end()));
        Scroll::End { smooth }
    }

    fn set(&mut self, mut next: Status) -> bool {
        if next.at_bottom {
            next.unseen = false;
        }
        let changed = next != self.status;
        self.status = next;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(offset: f64, content: f64, viewport: f64) -> Metrics {
        Metrics {
            offset,
            content,
            viewport,
        }
    }

    fn status(s: &StickToBottom) -> (bool, bool, bool) {
        let s = s.status();
        (s.following, s.at_bottom, s.unseen)
    }

    const NOTHING: Outcome = Outcome::NONE;

    fn following_at_end() -> StickToBottom {
        let mut log = StickToBottom::new(Options::default());
        log.connect(at(0.0, 1000.0, 200.0));
        log.scrolled(at(800.0, 1000.0, 200.0));
        log
    }

    fn scrolled_up() -> StickToBottom {
        let mut log = following_at_end();
        log.scrolled(at(500.0, 1000.0, 200.0));
        log
    }

    #[test]
    fn a_new_log_follows_and_counts_as_at_its_end_unless_initial_is_false() {
        let log = StickToBottom::new(Options::default());
        assert_eq!(status(&log), (true, true, false));
        let log = StickToBottom::new(Options {
            initial: false,
            ..Options::default()
        });
        assert_eq!(status(&log), (false, true, false));
    }

    #[test]
    fn connecting_a_following_log_jumps_to_the_end() {
        let mut log = StickToBottom::new(Options::default());
        let out = log.connect(at(0.0, 1000.0, 200.0));
        assert_eq!(out.scroll, Some(Scroll::End { smooth: false }));
        assert!(!out.changed);
        assert_eq!(status(&log), (true, true, false));
    }

    #[test]
    fn connecting_a_log_that_does_not_follow_stays_where_it_is() {
        let mut log = StickToBottom::new(Options {
            initial: false,
            ..Options::default()
        });
        let out = log.connect(at(0.0, 1000.0, 200.0));
        assert_eq!(
            out,
            Outcome {
                scroll: None,
                changed: true
            }
        );
        assert_eq!(status(&log), (false, false, false));
    }

    #[test]
    fn the_jump_to_the_end_reads_as_the_machines_own_scroll() {
        let mut log = StickToBottom::new(Options::default());
        log.connect(at(0.0, 1000.0, 200.0));
        assert_eq!(log.scrolled(at(800.0, 1000.0, 200.0)), NOTHING);
        assert_eq!(status(&log), (true, true, false));
    }

    #[test]
    fn content_that_grows_while_following_jumps_to_the_new_end() {
        let mut log = following_at_end();
        let out = log.resized(at(800.0, 1040.0, 200.0), 0.0);
        assert_eq!(out.scroll, Some(Scroll::End { smooth: false }));
        assert!(!out.changed);
        assert_eq!(log.scrolled(at(840.0, 1040.0, 200.0)), NOTHING);
        assert_eq!(status(&log), (true, true, false));
    }

    #[test]
    fn a_scroll_up_away_from_the_end_lets_go() {
        let mut log = following_at_end();
        let out = log.scrolled(at(500.0, 1000.0, 200.0));
        assert_eq!(
            out,
            Outcome {
                scroll: None,
                changed: true
            }
        );
        assert_eq!(status(&log), (false, false, false));
    }

    #[test]
    fn a_scroll_up_of_one_point_or_less_keeps_following() {
        let mut log = following_at_end();
        log.scrolled(at(799.0, 1000.0, 200.0));
        assert_eq!(status(&log), (true, true, false));
    }

    #[test]
    fn a_scroll_up_that_stays_within_the_threshold_keeps_following() {
        let mut log = following_at_end();
        log.scrolled(at(776.0, 1000.0, 200.0));
        assert_eq!(status(&log), (true, true, false), "24 points from the end");
        let mut log = following_at_end();
        log.scrolled(at(775.0, 1000.0, 200.0));
        assert_eq!(
            status(&log),
            (false, false, false),
            "25 points from the end"
        );
    }

    #[test]
    fn the_threshold_option_widens_the_end() {
        let at_48 = || {
            let mut log = StickToBottom::new(Options {
                threshold: 48.0,
                initial: true,
            });
            log.connect(at(0.0, 1000.0, 200.0));
            log.scrolled(at(800.0, 1000.0, 200.0));
            log
        };
        let mut log = at_48();
        log.scrolled(at(752.0, 1000.0, 200.0));
        assert_eq!(status(&log), (true, true, false));
        let mut log = at_48();
        log.scrolled(at(751.0, 1000.0, 200.0));
        assert_eq!(status(&log), (false, false, false));
    }

    #[test]
    fn a_negative_or_nan_threshold_counts_as_zero() {
        for threshold in [-5.0, f64::NAN] {
            let mut log = StickToBottom::new(Options {
                threshold,
                initial: true,
            });
            log.connect(at(0.0, 1000.0, 200.0));
            log.scrolled(at(800.0, 1000.0, 200.0));
            assert!(log.status().at_bottom, "{threshold}");
            log.scrolled(at(798.0, 1000.0, 200.0));
            assert_eq!(status(&log), (false, false, false), "{threshold}");
        }
    }

    #[test]
    fn a_scroll_back_to_the_end_follows_again() {
        let mut log = scrolled_up();
        let out = log.scrolled(at(780.0, 1000.0, 200.0));
        assert!(out.changed);
        assert_eq!(status(&log), (true, true, false));
    }

    #[test]
    fn a_scroll_down_that_stops_short_of_the_end_does_not_follow() {
        let mut log = scrolled_up();
        let out = log.scrolled(at(700.0, 1000.0, 200.0));
        assert_eq!(out, NOTHING);
        assert_eq!(status(&log), (false, false, false));
    }

    #[test]
    fn content_below_while_not_following_stays_put_and_is_unseen() {
        let mut log = scrolled_up();
        let out = log.resized(at(500.0, 1040.0, 200.0), 0.0);
        assert_eq!(
            out,
            Outcome {
                scroll: None,
                changed: true
            }
        );
        assert_eq!(status(&log), (false, false, true));
    }

    #[test]
    fn reaching_the_end_clears_unseen() {
        let mut log = scrolled_up();
        log.resized(at(500.0, 1040.0, 200.0), 0.0);
        log.scrolled(at(840.0, 1040.0, 200.0));
        assert_eq!(status(&log), (true, true, false));
    }

    #[test]
    fn rows_added_above_keep_the_rows_in_view_still() {
        let mut log = scrolled_up();
        let out = log.resized(at(500.0, 1100.0, 200.0), 100.0);
        assert_eq!(out.scroll, Some(Scroll::To(600.0)));
        assert!(!out.changed, "nothing arrived below");
        assert_eq!(log.scrolled(at(600.0, 1100.0, 200.0)), NOTHING);
        assert_eq!(status(&log), (false, false, false));
    }

    #[test]
    fn rows_removed_above_keep_the_rows_in_view_still() {
        let mut log = scrolled_up();
        let out = log.resized(at(500.0, 900.0, 200.0), -100.0);
        assert_eq!(out.scroll, Some(Scroll::To(400.0)));
        assert_eq!(status(&log), (false, false, false));
    }

    #[test]
    fn content_below_while_rows_go_above_is_unseen() {
        let mut log = scrolled_up();
        let out = log.resized(at(500.0, 940.0, 200.0), -100.0);
        assert_eq!(out.scroll, Some(Scroll::To(400.0)));
        assert_eq!(status(&log), (false, false, true));
    }

    #[test]
    fn a_host_that_anchors_itself_gets_no_scroll_and_no_unseen() {
        let mut log = scrolled_up();
        let out = log.resized(at(600.0, 1100.0, 200.0), 100.0);
        assert_eq!(out, NOTHING);
        assert_eq!(status(&log), (false, false, false));
        assert_eq!(log.scrolled(at(600.0, 1100.0, 200.0)), NOTHING);
    }

    #[test]
    fn a_shift_under_a_point_scrolls_nothing() {
        let mut log = scrolled_up();
        let out = log.resized(at(500.0, 1000.5, 200.0), 0.5);
        assert_eq!(out.scroll, None);
    }

    #[test]
    fn content_that_shrank_under_the_offset_keeps_the_rows_from_where_they_were() {
        let mut log = scrolled_up();
        let removed_above = 450.0;
        let content = 1000.0 - removed_above;
        let clamped_to_end = content - 200.0;
        let out = log.resized(at(clamped_to_end, content, 200.0), -removed_above);
        assert_eq!(out.scroll, Some(Scroll::To(500.0 - removed_above)));
        assert_eq!(status(&log), (false, false, false));
    }

    #[test]
    fn a_clamp_to_where_rows_removed_above_put_the_offset_keeps_a_released_log_released() {
        let mut log = following_at_end();
        log.release();
        let out = log.resized(at(780.0, 980.0, 200.0), -20.0);
        assert_eq!(out.scroll, None, "the browser already clamped it there");
        assert_eq!(log.scrolled(at(780.0, 980.0, 200.0)), NOTHING);
        assert_eq!(status(&log), (false, true, false));
        let out = log.resized(at(780.0, 1020.0, 200.0), 0.0);
        assert_eq!(out.scroll, None);
        assert_eq!(status(&log), (false, false, true));
    }

    #[test]
    fn rows_above_round_a_fractional_offset_so_the_rows_in_view_never_drift() {
        let mut log = StickToBottom::new(Options {
            initial: false,
            ..Options::default()
        });
        let mut now = at(100.25, 1000.0, 200.0);
        log.connect(now);
        for _ in 0..12 {
            now.content += 1.0;
            let out = log.resized(now, 1.0);
            let Some(Scroll::To(offset)) = out.scroll else {
                panic!("no scroll from {}", now.offset);
            };
            now.offset = offset;
            log.scrolled(now);
        }
        assert_eq!(now.offset, 112.0);
    }

    #[test]
    fn prepend_keeps_the_distance_from_the_end_even_at_the_top() {
        let mut log = StickToBottom::new(Options {
            initial: false,
            ..Options::default()
        });
        log.connect(at(0.0, 1000.0, 200.0));
        log.prepend();
        let out = log.resized(at(0.0, 1300.0, 200.0), 0.0);
        assert_eq!(out.scroll, Some(Scroll::To(300.0)));
        assert_eq!(status(&log), (false, false, false));
        assert_eq!(log.scrolled(at(300.0, 1300.0, 200.0)), NOTHING);
    }

    #[test]
    fn prepend_wins_over_following_for_one_change() {
        let mut log = following_at_end();
        log.scrolled(at(790.0, 1000.0, 200.0));
        log.prepend();
        let out = log.resized(at(790.0, 1300.0, 200.0), 0.0);
        assert_eq!(out.scroll, Some(Scroll::To(1090.0)));
        let out = log.resized(at(1090.0, 1340.0, 200.0), 0.0);
        assert_eq!(out.scroll, Some(Scroll::End { smooth: false }));
    }

    #[test]
    fn prepend_waits_through_a_change_of_the_scrollers_height_alone() {
        let mut log = scrolled_up();
        log.prepend();
        log.resized(at(500.0, 1000.0, 180.0), 0.0);
        let out = log.resized(at(500.0, 1200.0, 180.0), 0.0);
        assert_eq!(
            out.scroll,
            Some(Scroll::To(720.0)),
            "1200 - 180 - the 300 it saved"
        );
    }

    #[test]
    fn prepend_called_right_after_the_rows_went_in_keeps_the_view() {
        let mut log = scrolled_up();
        log.prepend();
        let out = log.resized(at(500.0, 1100.0, 200.0), 0.0);
        assert_eq!(out.scroll, Some(Scroll::To(600.0)));
    }

    #[test]
    fn up_page_up_and_home_let_go_at_once() {
        for key in [KeyName::Up, KeyName::PageUp, KeyName::Home] {
            let mut log = following_at_end();
            let out = log.on_key(key);
            assert!(out.changed, "{key:?}");
            assert_eq!(out.scroll, None);
            assert_eq!(status(&log), (false, true, false), "{key:?}");
        }
    }

    #[test]
    fn other_keys_let_go_of_nothing() {
        for key in [
            KeyName::Down,
            KeyName::PageDown,
            KeyName::End,
            KeyName::Space,
            KeyName::Text("k"),
        ] {
            let mut log = following_at_end();
            assert_eq!(log.on_key(key), NOTHING, "{key:?}");
            assert!(log.status().following, "{key:?}");
        }
    }

    #[test]
    fn an_up_intent_on_a_log_that_fits_its_scroller_does_nothing() {
        let mut log = StickToBottom::new(Options::default());
        log.connect(at(0.0, 150.0, 200.0));
        assert_eq!(log.intent(Intent::Up), NOTHING);
        assert!(log.status().following);
    }

    #[test]
    fn a_touch_lets_go_of_nothing_until_its_scroll_lands() {
        let mut log = following_at_end();
        assert_eq!(log.intent(Intent::Touch), NOTHING);
        assert!(log.status().following);
        log.scrolled(at(600.0, 1000.0, 200.0));
        assert!(!log.status().following);
    }

    #[test]
    fn scroll_to_bottom_follows_and_glides_to_the_end() {
        let mut log = scrolled_up();
        let out = log.scroll_to_bottom(true);
        assert_eq!(out.scroll, Some(Scroll::End { smooth: true }));
        assert!(out.changed);
        assert_eq!(status(&log), (true, false, false));
        for offset in [600.0, 700.0, 790.0] {
            log.scrolled(at(offset, 1000.0, 200.0));
            assert!(log.status().following, "{offset}");
        }
        log.scrolled(at(800.0, 1000.0, 200.0));
        assert_eq!(status(&log), (true, true, false));
    }

    #[test]
    fn release_lets_go_where_the_log_is() {
        let mut log = following_at_end();
        let out = log.release();
        assert_eq!(
            out,
            Outcome {
                scroll: None,
                changed: true
            }
        );
        assert_eq!(status(&log), (false, true, false));
        let out = log.resized(at(800.0, 1040.0, 200.0), 0.0);
        assert_eq!(out.scroll, None);
        assert_eq!(status(&log), (false, false, true));
    }

    #[test]
    fn a_log_not_yet_connected_hears_nothing_but_still_follows_on_request() {
        let mut log = StickToBottom::new(Options {
            initial: false,
            ..Options::default()
        });
        assert_eq!(log.resized(at(0.0, 1000.0, 200.0), 0.0), NOTHING);
        assert_eq!(log.scrolled(at(0.0, 1000.0, 200.0)), NOTHING);
        assert_eq!(log.intent(Intent::Up), NOTHING);
        log.prepend();
        let out = log.scroll_to_bottom(false);
        assert_eq!(
            out,
            Outcome {
                scroll: None,
                changed: true
            }
        );
        assert!(log.status().following);
    }

    #[test]
    fn a_disconnected_log_hears_nothing_until_it_connects_again() {
        let mut log = scrolled_up();
        log.disconnect();
        assert_eq!(log.scrolled(at(800.0, 1000.0, 200.0)), NOTHING);
        assert_eq!(status(&log), (false, false, false));
        log.connect(at(800.0, 1000.0, 200.0));
        assert_eq!(status(&log), (false, true, false));
    }
}
