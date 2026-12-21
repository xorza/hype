use crate::program::reported::Reported;

/// A result computed when it is first asked for, and kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Lazy<T> {
    #[default]
    Pending,
    Done(Result<T, Reported>),
}
