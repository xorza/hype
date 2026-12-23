# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **`core` in the compiler**, and `std` for what asks the system ([proposal](proposal-core.md)).
2. **x86-64-v3 and ARMv8.1**: the check at the start, number functions, and the code
   ([proposal](proposal-processor-floor.md)).
3. **`async`**, and `Net` with it.

With no place in the order yet: locals and their types in the debug info, dynamic linking on Linux, and the first release,
the tag `v0.1.0` by which a program elsewhere takes the library, with a rule for a version before `1.0.0` that breaks.
