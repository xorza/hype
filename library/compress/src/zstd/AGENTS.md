# zstd

From [RFC 8878](https://www.rfc-editor.org/rfc/rfc8878).

- **Written in Hype, with no `unsafe`**, from the RFC. It unpacks at [55 to 70% of its speed](../../../../docs/research/2026-12-26-compression-measured.md#unpacking).
  - Refused: a binding to `libzstd`, which Windows and macOS do not have, and by which a program for Linux is no longer one file for every Linux.
- **A packed block is read once all of it came**, as it is read from its end: 128 KiB at the most. It stands between bytes that say nothing, so that several are read at once at either end without a look at how many are left.
- **A window bounds an `Unpacker` and not `unpack`**, whose history is what it gives, which `bytes_max` bounds. The room of an `Unpacker` grows by what fills it, whatever window the file states, and then begins again at its front.
- **The program says how large a window may be**, and the documentation names 8 MiB, which the RFC has every reader take.
- **Where the RFC and `libzstd` differ, it is as the RFC has it**: a copy from before the window is an error, though all may still be in memory, so `unpack` and `Unpacker` take the same files; and so is [a stream of literals that is not used up](../../../../docs/research/2026-12-26-compression-measured.md#where-it-is-stricter-than-libzstd).
- **Frames that stand one after another are all read, and those to be skipped are.** One that needs a dictionary is `Unsupported`, until a program has one.
- **`scripts/zstd.py` makes what the tests read**, by Python's `compression.zstd` and by hand, and holds `libzstd` to say which are right, but where the RFC says other.
- **Three efforts**, near the levels 1, 3 and 9 [in size](../../../../docs/research/2026-12-26-compression-measured.md#packing), and at half of their speed. The search of level 19, a third smaller at a hundredth of the speed, waits for a program.
- **`Fast` and `Default` are one finder with one table or two, and `Best` goes over a list of places** and looks from the next two bytes on too, as [`libzstd`](https://github.com/facebook/zstd/blob/dev/lib/compress/zstd_double_fast.c) has them.
- **Which way each part of a block is written is told by what each would take**, to the bit: codes of its own, those of the block before, the usual ones, or none.
- **Shares of states are given one by one to who saves the most by it**, which is the best there is, or a bit off it.
- **A frame says how long it is and has a checksum**, as the tool `zstd` writes it. It asks a reader to keep 4 MiB at the most, of the 8 that every one has.
- **What is packed is held to what our own reader gives, and that to `libzstd`**, and its size to the levels 1, 3 and 9: within two in a hundred.
