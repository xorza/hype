use std::process::Child;

use crate::running::Ended;

/// The time alone is known, up to where the program is waited for, as what else it took is asked of these systems by unsafe code.
pub(super) const fn of(_child: &Child) -> Ended {
    Ended::Yes(None)
}
