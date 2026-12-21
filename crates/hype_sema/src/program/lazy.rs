use crate::program::reported::Reported;

/// A result computed when it is first asked for, and kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Lazy<T> {
    #[default]
    Pending,
    /// Being computed: asked for again before it is done, it needs itself.
    Running,
    Done(Result<T, Reported>),
}
