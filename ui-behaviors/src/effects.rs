/// Something only the host can do. A widget's state changes are read from the widget; effects
/// carry the events state can't express.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect<T> {
    /// Move real focus to `target`, showing the focus ring when `visible`.
    Focus {
        /// What takes focus.
        target: T,
        /// Whether focus shows its ring.
        visible: bool,
    },
    /// Scroll `target` into view.
    Reveal {
        /// What to scroll into view.
        target: T,
    },
    /// Tell assistive technology what the tree can't show, such as a selection change on rows a
    /// virtual list hasn't built. Data; the host words it in the user's language.
    Announce(Announcement),
    /// Tell assistive technology that the user removed `target`, such as a combobox's chip,
    /// which leaves nothing in the tree to read. The host words it in the user's language, as
    /// vercel's "Pear removed".
    Removed {
        /// What was removed.
        target: T,
        /// Its label, or `None` when it was never seen.
        label: Option<String>,
    },
}

/// What a list widget's [`Effect`] acts on: the listbox, or one of its rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListTarget<K> {
    /// The listbox itself.
    Owner,
    /// The row with this key.
    Item(K),
}

/// What an [`Effect::Announce`] tells assistive technology.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announcement {
    /// The number of selected rows changed to this.
    SelectedCount(usize),
    /// A combobox's filter now lists this many options.
    ResultCount(std::num::NonZeroUsize),
    /// A combobox's filter now lists nothing.
    NoResults,
    /// A command's action has run for a second and still runs, as vercel's "Loading".
    Pending,
}
