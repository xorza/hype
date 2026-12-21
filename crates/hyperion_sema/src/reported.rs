/// Stands where a result is missing because of an error the user is already told about: in a
/// tree's own errors or in `Program::errors`. So whoever meets it reports nothing more, as
/// rustc's `ErrorGuaranteed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reported(pub(crate) ());
