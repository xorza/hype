use std::process::Child;

use harness::metrics::Cost;

/// The system tells it by waiting alone.
pub(super) const fn may_have_ended(_child: &Child) -> bool {
    true
}

/// The time alone is known, up to where the program is waited for, as what else it took is asked of these systems by unsafe code.
pub(super) const fn of(_child: &Child) -> Option<Cost> {
    None
}
