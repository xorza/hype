# Tests

The bootstrap in C and the compiler in Hype share the cases in `cases/`, which the [harness](harness/AGENTS.md) runs. A folder there is a suite and a `.hype` file in it
is a case. The file beside it holds the expected result, with its extension naming what is checked.

- **`syntax/`** and **`manifest/`** — a source file or a manifest alone: its tree, `.ast`, or, where
  it does not parse, its errors as they print and the tree recovered, `.err`.
- **`fmt/`** — source files and manifests, and what `hype fmt` makes of them, `.fmt`: the compiler in
  Hype's alone.
- **`check/`** — a package checked: each body with its types, `.hir`, or its errors, `.err`; a
  package with warnings alone has both, the warnings in `.err`.
- **`mir/`** — the blocks each body of a package runs in, `.mir`.
- **`ir/`** — a program, and each function it runs as the backend of the compiler in Hype takes it,
  `.ir`: that compiler's alone. It is for `aarch64-linux`, and a case that the builder makes otherwise for another target
  has that in a file besides, as `.x86_64-linux.ir`.
- **`run/`** — a program that compiles, and what it gives however it runs, `.out`: what it prints,
  what is said of how it ended, and the status.
- **`target/`** — a program whose result is its target's, a part of the `.out` for each.
- **`build/`** — a program that is no executable, and what `build` says of it, `.out`.
- **`interpret/`** — what the bootstrap meets in `interpret`, such as the stack limit, `.out`,
  for `aarch64-linux`, whose system call numbers a case holds. Its status is 102 where the program does what has no meaning.
- **`packages/`** — whole packages as they lie on a disk, which a test names one by one.

`harness/` is no suite: it is the package in Rust that runs both compilers over all of this.

`crypto/` is no suite of cases: it holds the package [`hype.crypto`](../library/crypto/README.md) to what it is translated of, in a job of
CI of its own. `compare.py` gives made inputs to Go and to `harness`, a program over the package, and Wycheproof's vectors to the second, and `timing/` is what
Valgrind runs, with each secret marked as undefined.

`tls/` is none either, and holds [`hype.tls`](../library/tls/README.md) to others in that job:

- **`compare.py`** gives chains of certificates that are right, wrong, and with bytes changed to `harness` and `peer`, one program over the package and
  over rustls.
- **`bogo.py`** runs BoringSSL's tests of the protocol, whose other end is made to do wrong what can be done wrong, against `bogo/main.hype`. Which of them are
  left out, and what each error is called, is rustls' list with what differs here. How many pass is stated exactly, as h2spec's are: a floor lets a test of a security protocol go unseen.
- **`connect.py`** has `connect/client` and `connect/server` speak with OpenSSL and with Go.
- **`timing.py`** runs `timing/main.hype` under Valgrind, by the script of `crypto/`.

`http/` holds [`hype.http`](../library/http/README.md) to others there too:

- **`connect.py`** has `client` and `server` speak with Go, curl and nginx, each case without TLS, and with it by HTTP/1.1 and by HTTP/2. nginx passes what it is
  asked on to `server`, so one case holds both ends to it. Both servers have a body that is packed by gzip.
- **`h2spec.py`** has `server` answer [h2spec](https://github.com/summerwind/h2spec), which asks what RFC 9113 and RFC 7541 forbid. `h2spec/go.mod` pins a commit behind
  its last release, whose tests take a closed connection for the refusal it is.

`peers.py` is what the scripts of these four do alike: they fetch what they compare with, build, make certificates and run programs, none of which outlives its
case. `peers_test.py` holds it to that, and needs neither the network nor a compiler. What a comparison finds wrong is whole in `wrong.txt` of its folder.

`elementary/` holds the functions of `core`'s floats, as `exp` and `atan2`, to [MPFR](https://www.mpfr.org/) in that job: **`compare.py`** makes numbers of each kind that a function may get wrong,
gives them and CORE-MATH's lists of the hardest to `elementary`, a program over `core`, and computes the same by `libmpfr`. The lists are of a
[copy](https://github.com/mockingbirdnest/core-math) of CORE-MATH's repository, as the server of that turns most who ask away.

`kernels/` is a package of ten small loops, each of another kind, with a test of what it computes and a bench: what the compiler makes is timed by them, `hype bench --against` an older build. `code_sizes.txt` is
how many bytes of instructions they and `examples/tour` are, which `HYPE_BLESS=1 cargo gate-self the_code_is_as_large` writes. A size that a bench is of goes through `hidden`, as a loop of a size the compiler sees is
another loop. Refused: the times as a test, which fail by what else the machine does; the programs of a benchmark suite, most of whose code is input, output and libraries.

`support/` is a package of what the programs of `tls/` and `http/` do alike. `tls/bogo/main.hype` has its own, as it is built inside a copy of `hype.tls`.

`platform/` holds [`hype.platform`](../library/platform/AGENTS.md) to the systems' own headers, in the job `graphics`: **`layouts.py`** has a C program say how large
each struct is and where its fields are, and `layouts` print what is declared. **`methods.py`** asks the frameworks of macOS for the types of each method that is
declared, and of each that AppKit calls, in the job `desktop (macos-26)`, as a call with others would go wrong with no word of it.

`window/` holds [`hype.window`](../library/window/AGENTS.md) and [`hype.gpu`](../library/gpu/AGENTS.md) to what is seen, in the same job: **`compositor.py`** is a
compositor with no screen that runs `examples/triangle`, resizes it as it draws, and reads each picture, and compares what `events` prints of what it is told. It speaks the protocol itself, as a real one tells nobody
which picture was for which size. **`desktop.py`** does the same on the desktop of Windows, by what a person does there: it types, points, touches, resizes
and minimizes, and reads the screen. It takes the keys and the pointer of whoever sits there for half a minute. With `--pads` it has `events` make a gamepad by
[`IGameInputAutomation`](https://www.nuget.org/packages/Microsoft.GameInput) and move it, as GameInput takes a gamepad of tests in the process that listens alone.
Text is composed by a method of input within `events` too, `text_hand.hype`, which writes by the
[Text Services Framework](https://learn.microsoft.com/en-us/windows/win32/tsf/text-services-framework) under a class of its own, so Windows tells the window of it as of any. Refused: one of
Microsoft's, which is turned on for the whole account, and whose words change with its dictionary.
**`mac_desktop.py`** does it on a Mac, by `mac_hand.m`, a library in the program that gives AppKit the events. It needs nobody's leave and no screen, by
`--ticks`. On a lit screen, as those of CI have, it counts the ticks of the pace too. In CI it has no triangle either.

`terminal/` holds `std.terminal` to a terminal, in the jobs `graphics` and `desktop`: **`terminal.py`** types at a pseudo one, as a person does, and compares what the program there tells of
in a file, as the terminal has the rest. It looks at what the terminal was sent, and whether it is as it was after the end, after a panic and after a signal. On Windows it goes by a
pseudo-console, which has the keys of any terminal and takes the rest for itself.

`gpu/` holds [`hype.gpu`](../library/gpu/AGENTS.md) to what the GPU gives back, in the same job and with the validation layer: a program with no window
that computes, copies and draws, and compares numbers and pixels. Its shaders are in `gpu/shaders`, and
[`compile_shaders.py`](../library/gpu/compile_shaders.py) writes them as Hype. With `--whole` a GPU has to have what only some have, as that of CI does.
It runs in the job `desktop (windows-2025)` too, without the layer.
On ARM CI adds `--no-rays`: Mesa 26.2.4 crashes there in its own shader that builds a scene, with none of ours, and not on x86-64.
No machine of CI has Metal 4, so on a Mac it is run by hand, with `MTL_DEBUG_LAYER=1`.

What Windows lacks for these the job `desktop (windows-2025)` fetches, each held to a hash:

- **Mesa's `lavapipe` is of [`mesa-dist-win`](https://github.com/pal1000/mesa-dist-win), with Khronos' loader from [LunarG](https://vulkan.lunarg.com/doc/sdk/latest/windows/runtime_installer.html).**
  The user's choice. Its builds are one person's and not Mesa's, and [wgpu's CI](https://github.com/gfx-rs/wgpu/blob/trunk/.github/actions/install-mesa/action.yml) draws by them too. Refused:
  [`build-mesa`](https://github.com/mmozeiko/build-mesa), which is smaller and which no large project was found to use; `events` alone, by which nothing holds Vulkan's half of Windows.
- **The driver is named in the registry**, as the loader
  [reads no variable](https://github.com/KhronosGroup/Vulkan-Loader/blob/main/docs/LoaderInterfaceArchitecture.md#elevated-privilege-caveats) of a program with an administrator's rights, which those of CI have.
- **`GameInputRedist.dll` is from Microsoft's package**, 6 MB a run and on Microsoft's terms. The user's choice. Refused: a real gamepad by hand, which holds one change and not the next.

`bogo/` and `timing/` are no packages: `inside.py` builds each with a copy of the package's source, as they use what no program sees.

A case of the suites from `check/` on is a package, and one of `fmt/` is split as one. A line `//- world.map` starts the module of that
path, `//- package` the manifest, and what stands before the first is `main`, as rust-analyzer's
fixtures are split at
[`//- /path`](https://github.com/rust-lang/rust-analyzer/blob/master/crates/test-fixture/src/lib.rs).
A line `//- json/package` starts the manifest of a dependency in the folder `json`, and
`//- json/parse` its module, which a manifest names as `(path: "json")`. `//- workspace` starts the `workspace.hype` of the folder,
whose members are the packages of the case. The repository's `library`
is copied beside a program's package, so one names the standard library as
`(path: "../library/std")`. A package with no manifest is named `corpus.<case>`, a dependency
`corpus.<folder>`, and a manifest of a program names it so too: its executable is looked for under
that name. Every case has the repository's `core`, but one that is named `hype.core` and declares items of the
language itself, as those of their shapes and their errors do. It shows the whole of what it rests on, and is checked in 2 to 3 ms
where one with `core` takes 15 to 23 (a high-end laptop CPU), of which the changed copies are thousands.

Decisions:

- **What `crypto/`, `tls/` and `elementary/` compare with is fetched by its job, at a commit it names**, and not kept here. Who names `std` fetches every file
  of a commit, and Wycheproof's are 34 MB. So the gate on a developer's machine needs neither Go nor the network. Cost: a mistake that only the
  comparison finds is told by CI alone.
- **What a function gives away on purpose is a line of `public.supp` by its name**, as whether a tag is the right one, or a call of `told` where the
  answer comes back to the program. Refused: a mark in the package, code that every program has for this one.
- **The extension says who must match a file.** `.out` is the language's: each compiler that builds
  the program gives it. `.err` is the same diagnostic from each compiler that reads the case.
  Both compilers print the same `.ast`, `.hir` and `.mir` dumps, which the bootstrap writes when they are blessed.
- **A place in the library is `LL:COL` in an expectation**, as [rustc's tests](https://rustc-dev-guide.rust-lang.org/tests/ui.html#normalization)
  have those in its own. Refused: the numbers, by which a line added to the library changes the file beside each case that names a later one.
  Cost: a wrong line in the library is found only where a run of one compiler is held to that of the other.
- **A case with a file the bootstrap leaves out belongs to Hype alone**, as does a case with a manifest that has
  `allow_effects`: told by the file and not by its name or a list, so it stands in the suite of its stage. Which file that is, its
  [`AGENTS.md`](../compiler/c/AGENTS.md) says.
- **One folder at the root, a suite a stage**, as rustc keeps
  [its suites](https://rustc-dev-guide.rust-lang.org/tests/compiletest) in `tests/`. `cases/` holds them alone, so what else
  a test needs, as the harness, is told from a suite by where it lies and not by a list. Refused: a
  folder of the package that runs them, which another compiler cannot reach for; and `language/`
  beside `compiler/`, which parts a case from one of the files beside it.
