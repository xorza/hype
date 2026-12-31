# A gate that reads the library less often

`cargo gate-all` takes 214 s and 3,140 s of processor time on a laptop with 16 logical cores, about 15 of them busy throughout. Half of the work is the text of `core` and `std`, 53,000 lines, read by each of some 10,000 compilers that the tests start.

## The plan

1. **`std` is optional**, by [its own plan](std-optional.md).
