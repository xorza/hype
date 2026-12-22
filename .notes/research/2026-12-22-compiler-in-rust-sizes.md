# The compiler in Rust, by size (2026-12-22)

Lines of the crates' `src`, unit tests in them included, at `2677275`: 76,132, of which `hype_corpus`, which is test
support, has 1,550.

| Part | Lines |
| --- | --- |
| `hype_sema`: names, types, `Mir`, the borrow check, the interpreter | 43,029 |
| of it, the borrow check | 2,408 |
| of it, the errors and their texts (`program/error.rs`) | 3,136 |
| `hype_codegen` | 9,467 |
| of it, aarch64 | 2,980 |
| of it, x86-64 | 2,760 |
| `hype_syntax` | 6,254 |
| `hype_link` | 4,667 |
| of it, DWARF and PDB | 1,459 |
| of it, Mach-O and PE | 1,842 |
| `hype_driver` | 3,857 |
| of it, `test`'s run and report | 433 |
| of it, `fmt`'s run | 170 |
| `hype_fmt` | 2,665 |
| `hype_collections`, `hype_source`, `hype_manifest`, `hype_target` | 4,643 |

`fmt`, `test` and the debug info are 4,727 lines, 6 %.
