/// Something only the host can do. A widget's state changes are read from the widget; effects
/// carry the events state can't express.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect<T> {
    /// Move real focus to `target`, showing the focus ring when `visible`.
    Focus { target: T, visible: bool },
    /// Scroll `target` into view.
    Reveal { target: T },
    /// Tell assistive technology what the tree can't show, such as a selection change on rows a
    /// virtual list hasn't built. Data; the host words it in the user's language.
    Announce(Announcement),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListTarget<K> {
    /// The listbox itself.
    Owner,
    Item(K),
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announcement {
    /// The number of selected rows changed to this.
    SelectedCount(usize),
    /// A combobox's filter now lists this many options.
    ResultCount(std::num::NonZeroUsize),
    /// A combobox's filter now lists nothing.
    NoResults,
}
