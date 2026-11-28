/// Two paths into the root state `S`: a shared read of the rows `C` and the widget state `M`,
/// and a split borrow that reads the rows while mutating the state. Build it with
/// [`lens!`](crate::lens!) so both paths name the same fields.
pub struct Lens<S, C: ?Sized, M> {
    pub(crate) read: for<'a> fn(&'a S) -> (&'a C, &'a M),
    pub(crate) split: for<'a> fn(&'a mut S) -> (&'a C, &'a mut M),
}

impl<S, C: ?Sized, M> Clone for Lens<S, C, M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, C: ?Sized, M> Copy for Lens<S, C, M> {}

impl<S, C: ?Sized, M> Lens<S, C, M> {
    /// Prefer [`lens!`](crate::lens!); this is for paths a field access can't express.
    pub const fn new(
        read: for<'a> fn(&'a S) -> (&'a C, &'a M),
        split: for<'a> fn(&'a mut S) -> (&'a C, &'a mut M),
    ) -> Self {
        Lens { read, split }
    }
}

/// `lens!(App => rows, list)`: a [`Lens`] over the fields `rows` and `list` of `App`. Field
/// paths work too: `lens!(App => files.rows, files.list)`. A widget with no rows, such as a
/// slider, takes one field: `lens!(App => volume)` is a `Lens<App, (), _>`.
#[macro_export]
macro_rules! lens {
    ($S:ty => $($rows:ident).+ , $($state:ident).+) => {
        $crate::Lens::<$S, _, _>::new(
            |s: &$S| (&s.$($rows).+, &s.$($state).+),
            |s: &mut $S| (&s.$($rows).+, &mut s.$($state).+),
        )
    };
    ($S:ty => $($state:ident).+) => {
        $crate::Lens::<$S, (), _>::new(
            |s: &$S| (&(), &s.$($state).+),
            |s: &mut $S| (&(), &mut s.$($state).+),
        )
    };
}
