# harness: `tests/`, CI, `editors/`, `docs/`

Every place is at commit `b7d0f43e`. In a batch, a file named without a folder is of `tests/harness/tests/hype/`. Nothing here was run: what an item says of a program follows from its code, but where it says otherwise.

## 1. Root causes

**A run of a program has no end but its own.** The harness starts thousands of programs, and only the one for the editor's server has a time limit. A program that hangs stops the lane until CI kills the job,
and one that ends by a signal ends the whole test, with no word on which case it was.

**A check that cannot fail looks like a check that passes.** Two tests look for a file by a name that nothing writes any more. The list of packages whose tests must run names seven of twenty-eight. h2spec that
prints nothing is green, and the status of TLS peers is not read. None was ever shown a planted fault.

**The harness hides differences that it should tell.** Four filters pass over what `bootstrap-c` says otherwise than `hype`: a path that cannot be read, a version, a number with `_f16`, and any wrong program that is a
changed copy. The two compilers are to agree, so each filter stands for a fault that somebody has to mend.

**Tests were of a compiler and not of the language.** So some of them went with the compiler in Rust: the search for accepted programs with undefined behaviour, the deepest tree, the exact bounds of nesting, the examples
of the design, and three numbers in the headers of executables. What stayed for the bootstrap alone, `hype` is not asked.

**One fact is written in several places, and one copy moves.** This is behind nearly every false sentence in the documents, the pins of rustls, the names in the editors, and the cases that expect the wrong
error.

**Each network script was written alone.** So each fetches, starts, waits and reports in its own way, and most lose what would explain a failure.

**The extension a user installs and the tools of the compiler's authors are one product.** Three grammars for the compiler's dumps go to every user, and they do not read a real dump.

## 2. Target

### Data structures

```rust
// run.rs
pub(crate) struct Run { pub(crate) end: End, pub(crate) stdout: String, pub(crate) stderr: String }
pub(crate) enum End { Status(i32), Signal, Late }
const LIMIT: Duration = Duration::from_secs(300);
fn output_of(command: &mut Command, input: &[u8], limit: Duration) -> Raw   // the one place that starts, reads, waits and kills
struct Raw { end: End, stdout: Vec<u8>, stderr: Vec<u8> }
```
What one run gave, and how it ended.
- No child outlives `output_of`: past `limit` it is killed and waited for, and the answer is `Late` with what it had printed.
- Both streams are read by a thread each, so a child that fills one never waits for the reader of the other. The end of both streams is waited for on a channel with `recv_timeout`, so a run costs no polling. A child that
  closes both and goes on is asked by `try_wait` each 5 ms. A grandchild that holds a pipe does not hold the test: its reader is left behind.
- `Signal` and `Late` equal no expectation: `transcript` writes `--- ended by a signal` or `--- not ended after 300 s`, and `HYPE_BLESS=1` refuses to write either.
- `LIMIT` is above the longest run there is, the 38 s in which the compiler built by the bootstrap builds the next, on a slow machine of CI too, and below the 30 minutes of a step. The interpreter of a changed
  program has `Duration::from_secs(2)`.

```rust
// src/side_by_side.rs
pub fn side_by_side<T: Sync + Debug, R: Send>(items: &[T], work: impl Fn(usize, &T) -> R + Sync) -> Vec<R>
```
- An item that panics does not stop the others. Once all have run, one panic names each item that did, by its position and the first 200 characters of its `Debug`, with its message.

```rust
// limits.rs
struct Form { name: &'static str, before: &'static str, open: &'static str, middle: &'static str, close: &'static str }
fn deepest(form: &Form) -> usize      // the last of 1..=256 that parses, by one run of `texts` for all
```
- The depth is found by trying and never written down, so a changed bound cannot leave the test green on a shallower tree. Less than 64 is a failure.

```rust
// examples.rs
enum Piece { Module(String), Manifest(String) }
fn pieces(design: &str) -> Vec<(usize, Piece)>    // with the line of the fence
```
- A fence marked `text` is no code. Any other is a manifest or a module, and one that is neither is a failure that names its line.

```rust
// src/executable.rs
pub enum Stated { Elf { is_stack_executable: bool }, MachO { system_min: u32 }, Pe { stack_reserve: u64 } }
impl Executable { pub fn stated(&self) -> Stated }
```
- What a file tells the loader and no other test reads. The reader has the offsets of the formats itself and shares nothing with either writer.

```c
/* compiler/c/src/sema/interpret.h */
enum { UNDEFINED_STATUS = 102 };    /* beside the 101 of a panic */
```
- `interpret` gives it for undefined behaviour alone. No external function, no steps left and no stack of the interpreter stay 1.

```python
# tests/peers.py, for the scripts of tests/crypto, tests/tls and tests/http
def fetch(url: str, path: Path) -> None                  # five tries, 120 s each, and a file that is whole or not there
def build(hype: Path, package: Path, output: Path) -> None
def answers_of(command, requests: Path) -> list[str]
def openssl(*words) -> None
class Program:                                           # with Program(command, says_port=True) as server: server.port
    def ended(self) -> Ended                             # waits TIMEOUT_SECONDS, then kills
@dataclass(frozen=True)
class Ended: status: int | None; output: str; errors: str     # None where it was killed
class Wrong:                                             # with Wrong(folder) as wrong: wrong.add(text); whole lines go to wrong.txt
```
- A `Program` never outlives its `with`. Its first line, the port, is waited for 30 s, and none is an `Ended` like any other.
- What a program said is kept where it is killed, so a timeout names its cause.

`tests/support`, a package named `tests.support`: `read_file`, `hex.digit`, `hex.bytes(heap, text: &Str) -> Option[Vec[u8]]` and `certified(heap, certificate: &Str, key: &Str) -> CertifiedKey`. `bytes` is `None` for an odd number of digits.

### Ownership graph

```text
the test process
├─ owns SCRATCH: Scratch                    static, locked: one run of the tests at a time
│  └─ owns a folder a test                  no two tests name one
├─ owns BOOTSTRAP, COMPILER, REPOSITORY     static, made once at first use, never changed
└─ a test, on a thread of its own
   ├─ owns Vec<Case | Check | Batch>        read from tests/ or made of a seed
   └─ side_by_side
      └─ ==== a thread a core ==== items are lent, results are given back by position
         ├─ owns its catch of a panic       told once all have run
         └─ output_of
            ├─ owns Child                   killed and waited for before it returns
            └─ ==== two reader threads ==== each owns one stream and sends its bytes over a channel
```

Shared ownership of today:

| Today | Verdict |
| --- | --- |
| statics `SCRATCH`, `BOOTSTRAP`, `COMPILER`, `BY_BOOTSTRAP`, `REPOSITORY`, `HOST` | stay: cargo gives a test function no argument, and `main.rs:45` says so |
| `Arc` or `Mutex` in the harness | A `Mutex` gathers what a test's threads find, at `main.rs:411`, `refactorings.rs:196` and `tests/harness/tests/corpus.rs:76`. Stays, none is added: `output_of` uses a channel |

### Call graphs

```text
cargo gate-test, cargo gate-self
└─ a suite: suites::{check, run, …}
   ├─ corpus.cases()                        [I/O: tests/<suite>/, once]
   ├─ texts::facts(cases)                   [I/O: one run of `texts` for 512]
   └─ side_by_side(cases)                   [fails: a panic that names each item]
      └─ output_of(compiler, LIMIT)         [I/O: a process] [fails: Signal, Late]
         └─ transcript → Outcome            [fails: Mismatch, told by the corpus at the end]

soundness::no_accepted_program_does_what_is_undefined, in gate-test
├─ Mutator over the cases of check/ and mir/ that have a `fn main`
├─ texts::facts                             [I/O: one run for 512] leaves those that parse and are the bootstrap's
└─ side_by_side(those)
   ├─ bootstrap check                       [I/O] a refusal ends it here
   └─ output_of(bootstrap interpret, 2 s)   [I/O] [fails: status 102, unless the text has `unsafe`]

images::an_executable_states_what_the_system_asks_for
└─ for each of the four targets: build → Executable::read → stated()

tests/{crypto,tls,http}/*.py
├─ peers.fetch                              [I/O: network, once; CI keeps the folder]
├─ peers.build
├─ with peers.Program(…) as server          [fails: Ended with no port]
└─ peers.Wrong                              [I/O: wrong.txt, which CI uploads]
```

### Modules

`tests/harness/tests/hype/`, after harness-16:

| File | What it holds | From |
| --- | --- | --- |
| `main.rs` | the list of modules, `SCRATCH` | |
| `beside.rs` | what a test copies of the repository: `library_beside`, `package_beside`, `children_beside`, `repository_beside`, `workspace`, `copy_tree`, `leave_out`, `leave_out_members` | `main.rs:48-54,244-336,1215`, `self_hosted.rs:595` |
| `compared.rs` | `Case`, `Check`, `Batch`, `Runs`, `Expects`, `Build`, `first_difference`, `hold` | `self_hosted.rs:82-430` |
| `suites.rs` | a test a folder of `tests/`, for both compilers | `main.rs:337-480`, `self_hosted.rs:434-760` |
| `mutants.rs` | changed copies | `self_hosted.rs:1645-1801` |
| `images.rs` | what is in an executable | `main.rs:482-544`, `self_hosted.rs:842-1000` |
| `commands.rs` | command lines, destinations, loading, workspaces | `main.rs:77-235,545-610,1015-1499`, `self_hosted.rs:31,1085-1460` |
| `processes.rs` | what a program asks of the system | `main.rs:611-1012`, `self_hosted.rs:761-830,1005-1080` |
| `limits.rs` | long and deep texts, and the memory they take | `self_hosted.rs:1466-1640` |
| `examples.rs`, `soundness.rs` | new | |

```text
suites, mutants, images, commands, processes, limits, examples, soundness, formatter, refactorings, …
   └─> compared ──> beside ──> run ──> (std)
          └──────> texts, program, host, bootstrap, compiler
```
No cycle: today `formatter.rs` and `refactorings.rs` take their helpers from `self_hosted.rs`, and that takes its own from `main.rs`.

### What went with the bootstrap in Rust, and comes back

Every test, check, script and decision of the tree before `9705fe97` was looked up by name. What is not here stands under `tests/harness`, beside the code in Hype or C, or was of the Rust code alone.

| Lost | Comes back in |
| --- | --- |
| the examples of `docs/DESIGN.md` parse | harness-13 |
| the deepest tree is checked, in twelve forms; what is accepted is run, and does nothing undefined | harness-15 |
| the exact bounds of nesting | harness-9 for chains, front-12 for brackets, blocks and types |
| manifests with changes give the same tree in both compilers | harness-2 |
| the texts of the errors of a manifest | harness-12 |
| what a header of an ELF, a Mach-O or a PE file states | backend-21 for the bounds, harness-18 for the values |
| the encoders of the bootstrap, instruction by instruction | c-17 |
| `Cargo.lock` holds this one package, which `tests/harness/AGENTS.md:21` still says | harness-2 |
| two bootstraps give the same bytes of `hype` | harness-19, by two more routes |
| three reasons that stood in doc comments: the rules of a character's width, the 256 levels, how deep `interpret` goes | harness-25 |

### Decisions

- **The harness is split by what is asked and not by which compiler answers.** A test of the language is one function that is given a compiler, and a `#[test]` for each, as `lists_addresses` is (`main.rs:486`). Refused: a file a compiler,
  as today, by which `hype` is not asked what the bootstrap is. Own reasoning.
- **A run has one limit in one place, by threads of `std`.** Refused: the crate `wait-timeout`, as the package has no dependency; a limit by `timeout(1)`, which Windows has not; a limit for each case, as a slow machine makes it fail by chance.
- **A program that is killed or late is a mismatch of its case.** Refused: a panic, which hides the cases after it.
- **`bootstrap-c interpret` tells undefined behaviour by its status.** Refused: the harness reads the words, which change. 101 is a panic here already, and
  this is the next. Own reasoning.
- **The examples are read by the parsers there are.** The harness puts statements into a function and items into a module. Refused: a third grammar in both compilers, for one test; examples that are whole programs, which would make them
  three times as long.
- **CTest stays whole for who works on the bootstrap, and CI's gate leaves out of it what the harness asks too.** Refused: no suites in CTest, by which a sanitizer build of the bootstrap would need cargo.
- **There is no suite for command lines and no runner for one.** What both compilers print alike is a test of `commands.rs`; what is C's alone stays in `driver.cmake`. Refused: a case format with steps, which is a language of its own for some forty tests.
- **Exact counts where all that decides them is pinned**: 146 of h2spec, 1,061 passed and 1,043 not implemented of BoringSSL's. Refused: a floor, which lets eleven tests of a security protocol go unseen.
- **The bytes of `hype` are compared by their sums across hosts**, which each host's test writes. Refused: the executables as artifacts, four of some 15 MB a push.
- **The generated `parser.c` stays where it is until the rule that makes most of its 10,582 states is found.** What comes of that says whether anything else is worth doing. Refused for now: a branch of its own that Zed pins, one more step for each change of the grammar; taking it out of the history, by which every clone and every pinned commit changes.
- **The remainder of a float is a function of `core`, exact, with the sign of the number divided**, as [`math.Mod`](https://pkg.go.dev/math#Mod) and C's `fmod`. `docs/DESIGN.md` sends a reader to it and it is not there. Refused: a line in the roadmap, by which who needs one works it out by a division, which is not exact. Cost: one function more in `core`.
- **The audit of 2026-12-24 is gone through once**: what of its 38 recommendations still waits goes to "Not decided yet" in `docs/DESIGN.md`, and the file goes, as it has no facts and nobody cites it. Refused: left as it is, by which a reader cannot tell what was taken.
- **A chain of one operator, of calls, of alternatives or of `else if` is as long as it likes**, as `docs/DESIGN.md:303` says, and both compilers learn it: today each refuses a sum of 255 numbers. rustc and C compilers build one of 2,000. The depth of 256 stays for what nests. Refused: the document gives way and a chain counts by its length, by which a generated sum is an error and the way out is a bracket. Cost: each walk over the tree goes along a chain by a loop.
- **The grammars for the compiler's own dumps go**, `.ast`, `.hir`, `.mir` and `.err`, and both extensions have one language. Only who works on the compiler opens these files, and five forms that `hype` prints are in none of the grammars. Refused: repaired and held by a test, or in an extension of the authors' own, by which each change of a dump is still a change of a grammar. Cost: a dump has no color in an editor.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

harness-1 to harness-15 are checks and faults, harness-16 to harness-20 the structure, the rest is upkeep.
**The order with other areas.** harness-16 moves tests and changes none. It goes before backend-12, backend-19 and backend-21, whose places then are `suites.rs`, `limits.rs` and `images.rs`; if one of them is taken first, harness-16
moves what it left. `formatter.rs`, `lsp.rs`, `messages.rs`, `releases.rs`, `refactorings.rs` and `run_and_test.rs` are not split, so front-5, front-14, front-20 and backend-35 may go at any time. The test of the layers of `sema`, `layers.rs`, is a file of
its own and belongs to sema-tables-10. A test that c-14 or driver-12 adds to `main.rs` goes to `commands.rs` once that is there.

#### harness-1. A run has an end, and one fault hides no other
Files: `run.rs`, `texts.rs`, `processor.rs`, `releases.rs`, `debugger.rs`, `self_hosted.rs`, `tests/harness/src/{side_by_side,corpus}.rs`, `tests/harness/tests/corpus.rs`
Needs: nothing      Waits for the owner: nothing
- [ ] `run.rs:33-45`: `ended` and `fed` wait for a program for as long as it takes. `texts.rs:98-106`, `releases.rs:962`, `processor.rs:67`, `self_hosted.rs:1110-1117` and `debugger.rs:370,426,531` start programs beside them, with no limit either. A compiler that
      hangs, which soundness and the checkers' areas have programs for, stops a lane of CI for 30 minutes and names nothing. Target: `output_of` as in section 2, and the others by it.
      Test: in `run.rs`, by the test executable itself started with the name of an ignored test that sleeps: a limit of 100 ms gives `End::Late` with the line it printed before, in less than 5 s, and `transcript` ends with `--- not ended after`.
- [ ] `run.rs:137`: a program that ends by a signal panics with "the program ends by itself" and no name. Target: `End::Signal`, and the transcript has the line `--- ended by a signal`.
      Test: on Unix, `kill -SEGV $$` by `sh` gives `End::Signal` and that line.
- [ ] `tests/harness/src/side_by_side.rs:28-33`: the first item that panics ends the test, and the results of all others are lost. Target: as in section 2.
      Test: beside the one in `tests/harness/tests/corpus.rs:216`: of five items the second and the fourth panic; the message has both positions and both texts, and all five were worked on.
- [ ] `run.rs:42`: `fed` writes the whole input before it reads, by the word that a pipe holds it. Target: the input is written by a thread, as in `texts.rs`, and a program that does not read it is no error of the test.
      Test: 1 MiB given to a program that reads nothing and prints a line.

#### harness-2. Checks of the harness that nothing can fail
Files: `self_hosted.rs`, `formatter.rs`, `tests/harness/tests/corpus.rs`, `tests/harness/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `self_hosted.rs:1119`, `formatter.rs:371`: both look for `.hype-0`, and what a write leaves is `.hype-` with the time of the clock (`compiler/hype/driver/src/whole_file.hype:64`). Target: no name in the folder starts with `.hype-`.
      Test: with the line that removes the file taken out by hand, both fail.
- [ ] `self_hosted.rs:484-492`: seven packages are asked for by name whether their tests ran. `hype.http` and ten of the compiler's are not among them, so their tests may stop to run and nobody sees it. Target: each member of `workspace.hype` whose files hold a `test` is asked for.
      Test: that test. A member with its tests taken out by hand is not asked for, one that the run leaves out fails.
- [ ] `self_hosted.rs:536-546`: changed texts are made of `tests/syntax/` alone. The parsers of manifests are compared on right files and the cases, no more. Target: 16 changes of each case of `tests/manifest/` too, given as manifests.
      Test: the lane has 16 for each case of both folders. If the two differ, that is a fault for this batch to mend.
- [ ] `tests/harness/AGENTS.md:21`: "CI's `--locked` keeps `Cargo.lock` to this one package". `--locked` only refuses a lock that is not current, so a dependency that is added to both files passes. Target: the test, and the sentence names it.
      Test: `Cargo.lock` has one `[[package]]`, named `harness`.
- [ ] `self_hosted.rs:1082`: the comment "The first line of what is told…" stands above a test on names that start with a dot. Target: above `a_command_line_is_refused_as_the_bootstrap_refuses_it`, `:1124`, which it describes.

#### harness-3. Network checks that could not fail
Files: `tests/http/h2spec.py`, `tests/http/connect.py`, `tests/tls/{connect,bogo}.py`, `tests/crypto/vectors.py`, `tests/tls/harness/src/main.hype`, `library/crypto/src/hkdf.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `tests/http/h2spec.py:33-39`: where h2spec prints nothing the script says "nothing ran" and gives 0. Target: right is the last line `146 tests, 146 passed, 0 skipped, 0 failed` alone, and the run has a limit of 300 s.
      Test: a stand-in that prints nothing gives 1, and one that skips all gives 1.
- [ ] `tests/tls/connect.py:232-269`: the status of neither end is read, so a connection that ends badly behind its text passes. Target: both are 0, but where the case says that the peer ends with an error.
      Test: each right case has 0 and 0; one that has not is a bug of its own. Needs Go and OpenSSL.
- [ ] `tests/tls/bogo.py:27`, `:127`: 1,061 tests pass and 1,050 are asked for. Target: `PASSED = 1061` and `UNIMPLEMENTED = 1043`; any other number fails and prints both.
      Test: one more pattern in `DISABLED` fails. Needs Go.
- [ ] `tests/crypto/vectors.py:24-29,183-189`: a file whose groups are all left out gives no request, and nothing says so. Target: each file gives at least one, or it is an error with the file's name.
      Test: a file whose groups are all of an unknown size.
- [ ] `tests/crypto/harness/src/operations.hype:133`: the test program refuses what is longer than 255 hashes itself, so the check of `library/crypto/src/hkdf.hype:26` is never met. Target: `hkdf` in `tests/crypto/vectors.py` leaves those vectors out and says why, and the line in the program goes.
      Test: in `hkdf.hype`, `expand` to 8,160 bytes with SHA-256 works; that 8,161 ends in a panic is by reading, as no unit test holds one.
- [ ] `tests/tls/harness/src/main.hype:74`: a line with an odd number of digits is read as if it were whole. Target: `None`, and the answer `error`, as in `tests/crypto/harness/src/request.hype`.
      Test: `abc` as a certificate.
- [ ] `tests/http/connect.py:29-60`: nothing shows that nginx was asked by HTTP/2. Target: `if ($server_protocol != "{protocol}") {{ return 505; }}` in `NGINX`.
      Test: with the word changed by hand each case of that talk fails. Needs nginx.

#### harness-4. What CI fetches is fetched once
Files: `tests/peers.py` (new), `tests/crypto/vectors.py`, `tests/tls/{compare,bogo}.py`, `.github/workflows/ci.yml`
Needs: nothing      Waits for the owner: nothing
- [ ] `tests/crypto/vectors.py:170-176`, `tests/tls/compare.py:28-32`, `tests/tls/bogo.py:85`: 63 files are asked for one by one, in two jobs and at each push. Each has five tries now and no time limit. Target: `peers.fetch` for all, with a limit for each try, and
      `actions/cache` over the folder of what was fetched, its key the hash of the three scripts, which hold the commits.
      Test: a path that does not exist ends with status 1 and names itself; a file cut short is not kept.

#### harness-5. The scripts start and end a program in one way
Files: `tests/peers.py`, all scripts of `tests/{crypto,tls,http}/`
Needs: harness-3, harness-4      Waits for the owner: nothing
- [ ] `tests/tls/connect.py:185-191`: `port_of` reads a line with no limit, and what it raises neither caller catches, so `list(pool.map(…))` loses the results of every case. Target: `peers.Program`; a server with no port is the result of its case.
      Test: a server that prints nothing fails its cases within 30 s, the others are told, and no process is left.
- [ ] `tests/http/connect.py:168-218`, `:247-266`: the same with the server's first line, `:206`; and on a timeout the case says "it did not end" and drops what the program printed. Target: `peers.Program`, and the last 400 characters of both streams in the message. `TIMEOUT_SECONDS` is 90, above the 60 s
      after which the package itself says why.
      Test: a case against a server that never answers names what the client said.
- [ ] `tests/http/connect.py:220-238`: nginx gets a port that another program may take in between. Target: it is started again, three times at most, where it ends with "Address already in use".
      Test: with the first port held by hand the run is green. Needs nginx.
- [ ] `tests/crypto/compare.py:36,47`, `tests/tls/compare.py:195`: a wrong line is printed cut, and then lost. Target: `peers.Wrong`, `folder/wrong.txt` with whole lines, which harness-14 uploads.
      Test: one expected answer changed by hand is in `wrong.txt` whole.
- [ ] `answers_of`, `openssl`, `build` and the making of certificates are written two to five times over these scripts. Target: `tests/peers.py`. Test: each script gives the counts it gave.

#### harness-6. The same inputs by a seed, and inputs that were missing
Files: `tests/crypto/peer/main.go`, `tests/tls/compare.py`, `tests/tls/harness/src/main.hype`, `tests/tls/peer/src/main.rs`, `tests/http/connect.py`, `tests/http/client/src/main.hype`
Needs: harness-5; net-libs-14 for the fourth and the fifth item      Waits for the owner: nothing
- [ ] `tests/tls/compare.py:149`: one `random.Random` is drawn on by all rounds, by lengths that differ with the fresh keys of `signed_questions`, so a seed does not give a failure again. Target: `random.Random(f"{seed}:{number}")` for each round, and the rounds draw on the cases of
      x509-limbo before the signed ones are added, or name a signed one by its place.
      Test: two runs of one seed write the same lines outside `signed_questions`.
- [ ] `tests/crypto/peer/main.go:257`: the salt of PSS is random in each run. Target: `rand.NewChaCha8` of the seed. Test: two runs of one seed write the same requests. Needs Go.
- [ ] `tests/crypto/peer/main.go:297`: no key of RSA with more than 4,096 bits was ever read or used, and the package takes 8,192. Target: one such key as a constant, given to `rsa_sign` beside the others, once a run.
      Test: the signature is Go's.
- [ ] `tests/tls/compare.py:51-53`: the time is cut to a whole second, which hides `rfc5280::validity::notafter-fractional`. Target: a line has seconds and nanoseconds; `Time.from_unix(s, ns)` in the harness, `Duration::new(s, ns)` in the peer.
      Test: that case gives `Ok` in both.
- [ ] `tests/tls/compare.py:86-120`: no certificate has a compressed key. Target: a P-256 key written by `openssl pkey -ec_conv_form compressed`, once as the authority's and once as the server's.
      Test: both sides refuse both.
- [ ] `tests/http/connect.py:134-150`: no case has an answer that is read slowly beside another request. Target: a client that starts to read a long answer late and in pieces of 32 KiB, while a second request on the same connection is answered.
      Test: the second is answered before the first ends, and the first is whole, by HTTP/2 against `hype` and against Go.

#### harness-7. The times of secrets are held for what TLS signs with
Files: `tests/crypto/timing/`, `tests/crypto/timing.sh`, `tests/tls/timing/`
Needs: net-libs-18      Waits for the owner: nothing
- [ ] `tests/crypto/timing/src/main.hype:84-90,109-125`: `ecdsa.PrivateKey.sign`, `ecdsa.PrivateKey.generate` and `rsa.sign_pss` never run with a marked secret, though `library/crypto/AGENTS.md:14` says that each does. Target: each runs with `SecretRandom`, which moves from `tests/tls/timing/main.hype:27-37` to `marks.hype`.
      Test: with the entries of `public.supp` taken away by hand, each name is in the output. Needs Valgrind.
- [ ] `tests/tls/timing/main.hype`: `base64.decode_secret` never runs with one either. Target: `by_pem`, a key read from marked PEM. Test: as above.
- [ ] `tests/crypto/timing.sh`: nothing shows that a mark arrives. Target: `timing leaks` branches on one marked byte; it runs first and must end with 1. Test: that run.

#### harness-8. The editors do what their documents say
Files: `editors/zed/`, `editors/vscode/package.json`, `editors/AGENTS.md`, `editors/check_grammars.py`, `editors/tree-sitter-hype/grammar.js`, `compiler/hype/syntax/src/parser.hype`, `tests/syntax/blocks.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `editors/zed/src/lib.rs:15-29`: with a path in the settings Zed starts that program itself and never asks the extension, so the documented setting starts `hype` with no word, a usage error. Target: the extension reads no settings and gives `worktree.which("hype")` with `lsp`; `editors/AGENTS.md:51-52` shows
      the setting with `"arguments": ["lsp"]`. Test: by hand in Zed with that setting.
- [ ] `editors/vscode/package.json:14`: the floor `^1.151.0` has no reason. Target: `^1.64.0`, the first with all that the extension names; the sentence in `editors/AGENTS.md` goes. Test: it installs in 1.64.
- [ ] `editors/zed/languages/hype/outline.scm`, `config.toml:4`: associated types are not in the outline, and Enter does not go on with `///`. Target: `(assoc_type "type" @context name: (name) @name) @item`; `["// ", "/// ", "//! "]`.
      Test: `check_zed_queries` compiles it.
- [ ] `editors/check_grammars.py:494`: the names that need no `use` are copied by hand, and the copy has a `Type` that the language has not. Target: `check_word_lists` holds each name of `NAMES` in `compiler/hype/sema/src/program/builtin.hype:27` but `Self` to both editors.
      Test: a name taken out of `highlights.scm` fails.
- [ ] `editors/tree-sitter-hype/grammar.js:355`, `compiler/hype/syntax/src/parser.hype:91-92`: "before `impl` or `dyn`", and `dyn` alone is taken. Target: "before `dyn`".
- [ ] `tests/syntax/blocks.hype`: no block opens on the line that closes another. Target: the case. VS Code colors one line of it wrong, which `editors/AGENTS.md` states and the TextMate comparison leaves out.
      Test: the `.ast` from both compilers, and `check_grammars.py` reads the file a second time with CR LF.

#### harness-9. What the documents state wrongly of the language
Files: `docs/DESIGN.md`, `docs/{todo,release-roadmap}.md`, `README.md`, `library/AGENTS.md`, `library/http/`, `tests/syntax/`, `compiler/hype/sema/src/program/error/marker_error.hype`, `compiler/c/src/sema/`
Needs: nothing      Waits for the owner: nothing
- [ ] `docs/DESIGN.md:40-44`: "only three things" is denied at `:71-72` and `:148`. Target: a fourth, what a value it was given carries: a `Mutex`, an `Atomic`, an allocator, a closure or a `dyn`.
- [ ] `docs/DESIGN.md:236`, `:495`, `:1282`: two of ten `async` functions are named, a list of commands lacks `bench`, and a list of warnings has two of three others. Target: the first and the third list go, the second gets `bench`.
- [ ] `README.md:67-71`: names one table that is made of Unicode's and not the one in `library/core/src/unicode.hype` nor that in `compiler/c/src/source/width.inc`, and not CORE-MATH, whose code is in `library/core/src/elementary.hype` and so in each `hype`. Target: all are named.
- [ ] `library/AGENTS.md:279`: names three libraries of Windows where `std` asks five. Target: `ntdll.dll` and `bcryptprimitives.dll` too, each with a link to where its reason stands.
- [ ] `compiler/hype/sema/src/program/error/marker_error.hype:138`: `@deprecated` is said to stand on "a `comptime` binding of a module", and it stands on one of an `impl` too. Target: "a `comptime` binding", in both compilers.
      Test: the `.err` files with that text.
- [ ] `library/http/AGENTS.md:89`, `:124-125`, `library/http/package.hype:1`, `docs/release-roadmap.md:13`, `docs/todo.md`: a plan that is gone is cited; `date` is called the one header that is added, where HTTP adds what frames a message too; "HTTP/1.1" of a package with HTTP/2; "two examples" of three; two entries that are done, on the order of the tests and
      the number of the runner's threads. Target: the clause goes, "the one a program may give itself", "HTTP/1.1 and HTTP/2", "three", and the entries go.

#### harness-10. The two compilers say one thing where the harness looked away
Files: `run.rs`, `self_hosted.rs`, `program.rs`, `compiler/c/src/{driver/program.c, manifest/manifest.c, sema/check.c, syntax/lexer.c}`, `tests/{check,syntax,packages}/`, `.gitignore`, `docs/ISSUES.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/c/src/driver/program.c:79-90`: for a path that cannot be read C prints the system's text with its number, and `hype` "no such file or folder" or "not a folder". `run.rs:19-26` and `self_hosted.rs:254-265` hide it. Target: C says those two in the words of `hype`, by `errno`, and any other as the system does; `is_unread` knows the two alone and
      `without_system_words` goes.
      Test: `a_workspace_is_read_as_the_bootstrap_reads_it` with a member that is missing and one that is a file, whole texts compared.
- [ ] `compiler/c/src/manifest/manifest.c:370-372`: C takes `version = "1.2"`, which `docs/DESIGN.md:459` refuses. Target: C says ``expected a version of three numbers, as `"1.4.0"` `` in the words of `hype`. The filter `versions`, `self_hosted.rs:1731-1736`, goes: changed versions are compared like all else.
      Test: `version = "1.2"`, `"1.2.3"`, `"01.2.3"`, `"1.2.3-a"`, `"1.2.3+b"` and `""` among the manifests of `self_hosted.rs:1158`.
- [ ] `compiler/c/src/syntax/lexer.c:293`: the suffix `_f16` is an unknown one, though `compiler/c/AGENTS.md:18` says that the parser takes all. `self_hosted.rs:513-521` leaves every file with `_f16` out. Target: the lexer takes it, the filter goes, and `known.c` leaves such files out as before.
      Test: `1.5_f16`, `5_f16` and the error for `0x5_f16` in `tests/syntax/literals.hype` and `err_literals`.
- [ ] `compiler/c/src/sema/check.c:1292`: `T.missing(x)` of a trait gives "is no function of the trait" where `hype` says "`T` has no method `missing`". Target: the words at `check.c:645`.
      Test: in `tests/check/err_traits.hype`, `trait T { fn a(self: &Self) }` and `fn f(x: &i32) { T.missing(x) }`.
- [ ] `tests/check/err_text_patterns.hype:25`, `tests/check/err_lent_constants.hype:62`: both get the error of an item that their copy of `core` lacks, and the rule they mean is held by `err_patterns` and by the line two above. Target: the two lines go, and "a text that is computed" in the comment.
      Test: the `.err` files lose those errors and nothing else.
- [ ] `tests/packages/own_core/build/x86_64-linux/app`: a built executable is in the repository. Target: deleted, `/tests/packages/**/build/` in `.gitignore`, and the entry of `docs/ISSUES.md` goes.

#### harness-11. Rules and limits that no case shows
Files: `tests/{run,check,syntax}/`, `.gitattributes`, `compiler/c/AGENTS.md`, `docs/DESIGN.md`, `tests/AGENTS.md`, `limits.rs` or `self_hosted.rs`
Needs: harness-9      Waits for the owner: nothing
- [ ] `docs/DESIGN.md:298`, `:364`, `:576`, `:751`: when a value ends is shown by a dump or not at all: a hidden name, a last expression before its `defer`, the sides of `&&` and `||`, a whole condition, the fields of a tuple, `a += b`.
      Test: `tests/run/end_order.hype`, whose status is the sum of the rules that are broken, 1, 2, 4, 8, 16, 32 and 64, so its `.out` is `--- status 0`. Both compilers give it.
- [ ] `docs/DESIGN.md:263-271`, `:454`, `:1026`: no suite has a function that C calls and that panics, a program without `std` whose check fails, a struct given to C by value, or the end of the stack.
      Test: `tests/run/called.hype` and `bare.hype` with `panic: index out of bounds` and 101; `struct_by_value.hype` with status 64; `out_of_stack.hype` with `panic: out of stack` and 101. All four were seen to do so. The first and the third are for `hype` alone, as they have an `extern` with a library.
- [ ] `docs/DESIGN.md:289`: the C bootstrap has no test of U+202A, U+2066 and U+2069 or of their neighbours, and neither has a shared case with CR LF. Test: `tests/syntax/err_direction.hype` has U+202A, U+202E, U+2066 and U+2069 refused, and U+2029, U+202F, U+2065 and U+206A in a text taken; `tests/syntax/crlf.hype`, with a
      line in `.gitattributes`.
- [ ] `tests/check/err_comptime_chain.hype`: shows that 129 waiting values are refused and not that 128 pass. Test: `tests/check/comptime_chain.hype` with 128. The bound goes to `docs/DESIGN.md:1073`.
- [ ] `compiler/c/src/sema/{check.c:1349, place.c:213, record.c:483, type_name.c:135, condition.c:139}`: the bootstrap refuses 256 nested boxes, 256 nested structs, 256 types that name each other in turn and conditions 512 deep, and `hype` does not. No document says so. Target: `compiler/c/AGENTS.md` states each and that the compiler in
      Hype stays below it; the texts say "the C bootstrap cannot", as `record.c:483` does, so nobody takes them for a rule of the language.
      Test: `tests/check/deep_types.hype` has 255 of each and passes both; 257 types in turn are refused by the bootstrap with that text and taken by `hype`, beside `a_chain_of_named_types_may_be_longer_than_the_syntax_nests` (`self_hosted.rs:1561`).
- [ ] `tests/AGENTS.md:56`: 69 cases declare items of `core` themselves, and nothing says why. Target: that a check with `core` takes 17 to 25 ms and without it 2 to 3 (a high-end laptop CPU), and that the changed copies are made of these.

#### harness-12. What a manifest and a workspace mean has shared cases
Files: `compiler/c/tests/fixture.c`, `tests/harness/src/fixture.rs`, `program.rs`, `tests/check/`, `tests/AGENTS.md`
Needs: harness-10      Waits for the owner: nothing
- [ ] `compiler/c/tests/fixture.c`, `tests/harness/src/fixture.rs`: a case cannot have a `workspace.hype`. Target: the line `//- workspace`, in both readers. Test: `tests/check/workspace.hype` with two members and a dependency of the workspace.
- [ ] `compiler/c/src/manifest/manifest.c:20-30,148-152,342-355`, `compiler/c/src/driver/program.c:98-425`: some 45 texts of either compiler are in no `.err`. The comparisons at `self_hosted.rs:1158,1284` show that the two agree, and not that what they say is right.
      Test: `err_manifest_keys` (an unknown key, a key twice, a key of the workspace), `err_manifest_values` (a wrong value for each key), `err_dependency_forms`, `err_workspace` (`members` that is no array, a member outside, a ring, two executables of one name).

#### harness-13. The examples of the design are read by both parsers
Files: `examples.rs` (new), `docs/DESIGN.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `docs/DESIGN.md`: its 52 fenced blocks were parsed by a test, and are by none now. Target: `a_block_of_the_design_is_code_or_a_manifest`, in `gate-test` for the bootstrap and in `gate-self` for `hype`. A piece starts at each line whose first character is no blank, `/`, closing bracket or `"`. One that starts with `@` or
      with the word of an item goes to the module, any other into `fn example() { … }`, all at the line they had. `{ ... }` is read as `{ }`. A block with a line `name =`, `members =`, `dependencies =` or `options =` in front is a manifest. The folder tree at `:396` is marked `text`.
      Test: `pieces` of a text with one block of each kind, and one of `let = 1`, which fails and names the line of its fence; the document has 51 that pass.

#### harness-14. CI runs every check, and each once
Files: `.github/workflows/ci.yml`, `compiler/c/AGENTS.md`, `AGENTS.md`
Needs: harness-5 for the artifact; c-17, which takes `tsan` out      Waits for the owner: nothing
- [ ] `compiler/c/AGENTS.md:77-83`: clang-format and clang-tidy are of the bootstrap's gate, and no lane runs them; `AGENTS.md:39` says that CI runs that gate. Target: both in the job `bootstrap-c` on x86-64, behind `debug`, whose compilation database clang-tidy reads. They come in the place of `tsan`, which c-17 takes out. The versions are named in the step.
      If the runner's system has no version 23, LLVM's own packages are added. The sentence in `AGENTS.md` says which hosts run what.
      Test: a line of 200 characters, planted, is red.
- [ ] `.github/workflows/ci.yml:64-71,75-79`: each host runs the shared cases on the bootstrap twice, by CTest and by `gate-test`. Target: in the job `gate`, `cmake --preset`, `cmake --build --preset` and `ctest --preset … --exclude-regex '^(syntax|manifest|check|mir|run|build|interpret|target)\.'`. The job `bootstrap-c` keeps
      them all, for TinyCC, `debug`, `asan` and `release`. This step took 177 s on Windows.
      Test: the log of the gate has `programs.`, `driver` and none of `check.`.
- [ ] `.github/workflows/ci.yml:147`: Go's cache is keyed by one of two `go.sum`. Target: `tests/**/go.sum`.
- [ ] `.github/workflows/ci.yml:153-167`: a compiler that did not build makes seven steps fail behind it, and the first has another condition than the rest. Target: an `id` for the step at `:148`, and `if: ${{ !cancelled() && steps.compiler.outcome == 'success' }}` for all eight.
- [ ] `.github/workflows/ci.yml:82`, `:87`, `:117-119`, `:143`: four steps ask apt for its lists, two of them in one job. Target: the input `apt-packages` of `setup`, and one step for `bootstrap-c`, which has no `setup`, with apt's own tries.
- [ ] `.github/workflows/ci.yml:127-167`: what differs is lost with the machine. Target: `actions/upload-artifact`, `if: failure()`, over `wrong.txt`, `bogo.txt` and `config.json`. Test: a run with one expected answer changed has the file.

#### harness-15. Deep texts, and what an accepted program does
Files: `limits.rs` and `soundness.rs` (new), `compiler/c/src/sema/interpret.{c,h}`, `tests/interpret/undefined_*.out`, `compiler/c/AGENTS.md`
Needs: harness-1      Waits for the owner: nothing
- [ ] `compiler/c/src/sema/interpret.c:866-874`: undefined behaviour ends with 1, as a missing function does. Target: `UNDEFINED_STATUS`. Test: the 17 files `tests/interpret/undefined_*.out` say `--- status 102`, and the other 6 stay.
- [ ] No test runs a program that a checker accepted by mistake. Target: `no_accepted_program_does_what_is_undefined` in `gate-test`: 48 changes, one each, of every case of `tests/check/` and `tests/mir/` with a `fn main(`, by one seed for each file. What parses, is the bootstrap's to read and is accepted goes to `bootstrap-c interpret` for 2 s. Status 102 fails, unless the text has
      `unsafe`; late, out of steps and any other end is no failure. That `hype` accepts the same programs is what the changed copies of `gate-self` hold.
      Test: more than 1,000 are asked of the checker and more than 50 come to an end; with the check of loans at a `return` taken out by hand it fails.
- [ ] No test checks a tree as deep as the parser takes, so a checker that needs more stack than its thread has is found by a user. Target: `the_deepest_tree_is_checked`, for both compilers, over twelve forms: `0 + (`, `-!`, `{`, `f(`, `if a > 0 { … } else { 0 }`, `else if`, `a +`, `+ a`, `loop {`, `while`, `S(s: … ).s`, and blocks that
      each assign `s.s = a`. `deepest` finds the last that parses.
      Test: that depth is at least 64 and `check` gives status 0 with no error, on each system, as the stacks differ.

#### harness-16. The two large files stand by what they ask
Files: `main.rs`, `self_hosted.rs`, the files of the table *Modules*, `tests/harness/AGENTS.md`
Needs: harness-1, harness-2, harness-10      Waits for the owner: nothing
- [ ] `main.rs` (1,499 lines) is of the bootstrap and holds the helpers of all; `self_hosted.rs` (1,801 lines) has 25 tests on ten subjects and the helpers of three other files. Target: the table in section 2. A move alone, names and texts stay, and the bullet on `tests/hype/` in `AGENTS.md` says the new rule.
      Test: `cargo gate-test -- --list` and `cargo gate-self -- --list` have the same names behind the last `::` as before.
- [ ] `self_hosted.rs:1660-1801`: the test of the changed copies is one function of 140 lines that makes, reads, sorts and runs them. Target: `changed(suite) -> Vec<Mutant>`, `placed(mutants) -> (Vec<Check>, Vec<Batch>)` and the test, in `mutants.rs`, as a commit of its own.
      Test: it writes the same folders under the scratch folder as before, by their list.
- [ ] `texts.rs:31`, `self_hosted.rs:522`: whether a path is a manifest is decided in two places. Target: `Text::of_file` alone.

#### harness-17. `hype` is asked what the bootstrap is
Files: `commands.rs`, `processes.rs`, `compiler/c/tests/driver.cmake`
Needs: harness-16      Waits for the owner: nothing
- [ ] `main.rs:615-990`: arguments, the environment, the input, a stream that is closed, a print that fails and a word that is no UTF-8 are tried in a program of the bootstrap alone, and `hype` has its own code for the start of a program. Target: each test takes the compiler, with a `#[test]` for each, as `lists_addresses`.
      Test: the seven, for both: `a_program_reads_its_arguments_and_its_environment`, `a_variable_is_found_by_its_name`, `a_program_reads_its_input`, `a_stream_that_is_closed_is_no_other_file`, `a_print_that_cannot_be_written_panics`, `an_argument_or_a_variable_that_is_not_utf_8_is_an_error`, `a_child_is_waited_for`.
- [ ] `main.rs:77-235`, `:545-610`, `:1015-1480`: the same for destinations, loading, links, rings, nesting of folders and workspaces, where the comparisons of `gate-self` hold that the two agree on some and not what is right. Target: as above, for all whose text both print. The usage text stays apart, as the commands differ. What `a_command_in_a_workspace_does_what_the_bootstrap_does` asks twice goes.
      Test: those tests, for both.
- [ ] A command line that c-14, driver-12 or driver-22 adds is a test here where both compilers have the command, and in `driver.cmake` where it is C's alone.

#### harness-18. What an executable states of itself
Files: `images.rs`, `tests/harness/src/executable.rs`
Needs: harness-16      Waits for the owner: nothing
- [ ] No test reads which macOS a file asks for, how much stack a Windows program gets, or that the stack of a Linux program is not executable. A wrong value runs on the machine of CI. The bytes are written by `compiler/hype/link/src/{macho.hype:101, pe.hype:82, elf.hype:460}` and `compiler/c/src/codegen/{macho.c:140, pe.c:58, elf.c:63}`. Target: `Executable::stated`.
      Test: `examples/tour` built by both compilers for the four targets: `LC_BUILD_VERSION` has `minos` 12.0, 0x000c0000; the stack reserve is 8 MiB, 0x800000; `PT_GNU_STACK` is there with the flags 6. The bounds of the three writers are of backend-21.

#### harness-19. One `hype` by more than one way
Files: `.github/workflows/ci.yml`, `suites.rs`, `docs/release-roadmap.md`
Needs: harness-14 to harness-16; c-6 for the last but one      Waits for the owner: nothing
- [ ] Until the compiler in Rust went, two compilers written apart had to give the same bytes of `hype`. Now nothing compares the bytes of one host with another's. Target: the test that builds the compiler for all four targets writes `sha256` sums to its scratch folder; the job uploads them; a job `same` holds the four files to be equal.
      Test: that job. If two hosts differ, that is a bug of its own.
- [ ] A fault that one C compiler puts into the bootstrap is in every `hype`. Target: in the job `bootstrap-c`, the bootstrap that TinyCC built and the one that GCC built each build `compiler/hype/driver` to an output of the same name, and the two are the same bytes. Some 20 s. A line in `docs/release-roadmap.md` says that from the first release the last released `hype` is a
      further way, compared after its second round, by [diverse double compiling](https://dwheeler.com/trusting-trust/).
      Test: that comparison.
- [ ] `.github/workflows/ci.yml:120-121`: the sanitizers see the cases alone, which are few and mostly right. Target: with `HYPE_BOOTSTRAP` the one of `asan`: `gate-test no_accepted_program` and `gate-self a_file_is_parsed a_changed_package`. It shows little before the arena is poisoned, which is c-6.
      Test: a read of one byte past a token, planted, is told.
- [ ] `.github/workflows/ci.yml:127-137`: the network is tried against other programs on Linux alone, and macOS has other code for sockets. Target: a job on `macos-26` with both `connect.py`, without nginx, each night and by hand, as it takes some three minutes of the dearest runner.
      Test: it is green once. Needs macOS.

#### harness-20. One package for what the test programs share
Files: `tests/support/` (new), `workspace.hype`, `tests/{http,tls,crypto}/**/main.hype`, `tests/crypto/harness/src/request.hype`, `beside.rs`
Needs: harness-3, harness-16      Waits for the owner: nothing
- [ ] `tests/http/client/src/main.hype:157`, `tests/http/server/src/main.hype:127`, `tests/tls/connect/client/src/main.hype:120`, `tests/tls/connect/server/src/main.hype:94`: one `read_file` four times, and the digits of a hex text twice. Target: `tests/support` as in section 2; `read_file` goes there too, as `std` gets none: it panics, which is right in a test alone.
      `tests/tls/bogo/main.hype:443` is built inside a copy of the package and keeps its own. `leave_out_members` takes out what is not the bootstrap's by the head of each path and not by a count of 13 lines.
      Test: `hex.bytes("")` is empty, `"0aF"` is `None`, `"0aFf"` is `[10, 255]`.

#### harness-21. One grammar
Files: `editors/`
Needs: harness-8      Waits for the owner: nothing
- [ ] `editors/tree-sitter-hype-{ast,hir,mir}/`, `editors/dump_rules.js`, their TextMate grammars, queries, pins and checks do not read a real dump, as `Call [T].first`, `dyn Clock + Sync` or `MulAdd(_1, _2, _3)`. Target: deleted, `.err` with them. Test: `check_grammars.py` is green and reads nothing of `sema`; both extensions have one language.
- [ ] `editors/tree-sitter-hype/src/scanner.c:244`: a closed block leaves its indent in the state, so equal places have unequal states. Target: `*scanner = (Scanner){.margin = scanner->margin};`, with the next change of the scanner and not alone. Test: the corpus parses as before.
- [ ] `editors/tree-sitter-hype/src/parser.c`: 17.9 MB. Target: `tree-sitter generate --report-states-for-rule -` first, and the rule it names is written with fewer states. Needs tree-sitter.

#### harness-22. Pins that are one fact
Files: `tests/tls/bogo.py`, `.github/dependabot.yml`
Needs: harness-4      Waits for the owner: nothing
- [ ] `tests/tls/bogo.py:23`: the commit of rustls is written there and at the head of the files of `library/tls/src`. Target: `bogo.py` ends with an error where the two are not one. Test: one digit changed fails.
- [ ] `.github/dependabot.yml`: the Go modules and the crates of `tests/tls/peer` are never proposed. Target: `gomod` for `tests/crypto/peer`, `tests/http/{peer,h2spec}` and `tests/tls/connect/peer`, and `cargo` for `tests/tls/peer`.

#### harness-23. The tour
Files: `examples/tour/`
Needs: nothing      Waits for the owner: nothing
- [ ] `examples/tour/src/main.hype:5,34-45,70`: `hype build` writes to the workspace's `build/` and not to the package's; from 27 it is the eighth step that is past 127 and not the ninth; `largest_side` of 100 by 100 with the limit 100 gives 99, as it stops one short. The program is the one that the README sends a reader to, and it shows the first days of the language. Target: the
      mistakes mended, `largest_side` without a limit, `Rect` with an `impl`, and one place each for `match`, a `Result` with `?`, a `Vec` with its `Heap` and a `test`, some 80 lines in all.
      Test: in the tour itself: `largest_side` is 100 for 100 by 100 and 9 for 9 by 11.

#### harness-24. The documents say one thing once
Files: `library/{http,tls,crypto}/`, `library/AGENTS.md`, `docs/DESIGN.md`, `docs/research/`
Needs: nothing      Waits for the owner: nothing
- [ ] `docs/DESIGN.md:458`: "A version only adds: a release that breaks takes a new name" has no word on a version before `1.0.0`. Target: "From `1.0.0` on a version only adds: a release that breaks takes a new name. One before it promises nothing, and the highest asked for is still the one that is built", with Go as the source and the two refused forms. Item 1 of `docs/release-roadmap.md` goes. Test: none, a document.
- [ ] `library/http/AGENTS.md:36-43`: "a number in one place", and then fourteen numbers. Target: whose limits they are, which are our own and why; the numbers stay in the code.
- [ ] `library/tls/README.md:66-68,88,120-121`, `library/crypto/README.md:50,54`: reasons and refused options that `AGENTS.md` has too. Target: a README says what a user sees, as what `SSL_CERT_FILE` does and how slow P-384 is.
- [ ] `library/crypto/AGENTS.md:25`, `:36`, `library/AGENTS.md:108`, `:274`, `docs/DESIGN.md:807`: measurements with no source. Target: a dated file in `docs/research/` for each package, measured again, or the number goes.
- [ ] `docs/research/2026-12-24-language-audit.md`: a journal of advice with two dead links. Target: what still waits goes to "Not decided yet", and the file goes. The other files that nobody cites stay; `2026-12-22-x86-64-and-windows.md` is cited where `ntdll.dll` is named.

#### harness-25. What the removal left behind
Files: `tests/harness/src/{lib,suite}.rs`, `tests/harness/clippy.toml`, `self_hosted.rs`, `README.md`, `compiler/c/tests/fixture.c`, `compiler/c/AGENTS.md`, `editors/tree-sitter-hype/grammar.js`, `compiler/hype/{source/src/width,syntax/src/error}.hype`
Needs: harness-10      Waits for the owner: nothing
- [ ] `tests/harness/src/lib.rs:1` "a dev-dependency of the crates whose tests it runs", `suite.rs:6-8` "apart from every crate", `clippy.toml` with `allowed-wildcard-imports` of the modules `x86_64`, `aarch64` and `arch`, which are gone. Target: "What the tests of both compilers read cases and executables by"; "apart from every compiler"; the key goes.
- [ ] `README.md:27-28` "whose version `rust-toolchain.toml` pins" with no folder; `compiler/c/tests/fixture.c:86` names `corpus.rs` for what `src/fixture.rs` does; `editors/tree-sitter-hype/grammar.js:526` has `Parser::head`. Target: `tests/harness/rust-toolchain.toml`, `fixture.rs`, `Parser.head`.
- [ ] `compiler/hype/source/src/width.hype:16`: says that a character is measured alone and no more why. Target: that terminals differ on a sequence joined by U+200D, and that the rules of the crate `unicode-width` are refused, as they measure such a sequence whole and are wrong on each terminal that does not join it.
- [ ] `compiler/hype/syntax/src/error.hype:16-18`: 256 has its reason and not its source. Target: that it is the default of clang's [`-fbracket-depth`](https://github.com/llvm/llvm-project/blob/main/clang/include/clang/Basic/LangOptions.def), and that a stack that grows is refused, as every later stage would need it.
- [ ] `compiler/c/src/sema/interpret.h:4`: `interpret` gives a program 8 MiB of stack, as a built one has, and only the number says so. Target: a sentence in `compiler/c/AGENTS.md` with the cost, that the interpreter's own calls nest as deep.
- [ ] The harness is checked for more of this by one search. Test: `git grep -nE 'compiler/rust|crates/|in Rust|dev-dependency'` outside `docs/research/`, `editors/zed/` and `tests/tls/peer/` finds only sentences on the harness or on Rust the language; the same command finds the lines above before the batch.

#### harness-26. A line of the library is no part of a case
Files: `tests/harness/src/corpus.rs`, `compiler/c/tests/fixture.c`, 26 expected files of `tests/`
Needs: harness-12      Waits for the owner: nothing
- [ ] `tests/run/channels.out:23` and 25 more files hold a line and a column of a file of `core` or `std`, so an edit of the library changes cases that ask nothing of it. Target: both readers write `hype.std/src/scheduler.hype:LINE:COL` for those two packages, as rustc's
      [UI tests](https://rustc-dev-guide.rust-lang.org/tests/ui.html#normalization) do with `$SRC_DIR`; a case with a dependency of its own holds a true place.
      Test: a blank line at the head of `library/core/src/simd.hype` changes no expected file.

#### harness-27. A changed program is told of alike
Files: `compared.rs`, `mutants.rs`, `tests/harness/AGENTS.md`
Needs: harness-16, and what changes a verdict or a text in both compilers: c-7 to c-16, soundness-2 to soundness-16, soundness-18, soundness-19, sema-tables-1, sema-tables-3 to sema-tables-6, sema-tables-8, sema-tables-9, sema-bodies-1 to sema-bodies-4, sema-bodies-6, sema-bodies-10, sema-bodies-11, front-1, front-7, front-10 to front-12, front-21      Waits for the owner: nothing
- [ ] `self_hosted.rs:103-106`: a changed copy that parses and is wrong need only be refused by both, as "the bootstrap tells some errors in other words, and goes on from an error to others". The two are to agree. Target: in two steps, each green. First the first error is compared, its place and its text. Then all that is told, and `Expects::Verdict` goes.
      Test: the lane itself. What it finds is mended in the compiler that `docs/DESIGN.md` says is wrong, with a case in `tests/check/`; a difference that is not mended at once is in `docs/ISSUES.md`, and never a filter.

#### harness-28. Programs in strings of CMake become cases
Files: `compiler/c/CMakeLists.txt`, `compiler/c/tests/programs.cmake`, `tests/{check,run}/`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/c/tests/programs.cmake:113-262`: programs of arrays, tuples, structs, references and moves, with what the bootstrap says of them, are asked of the bootstrap alone. Target: cases of `tests/check/` and `tests/run/`. What is of C's own output, as `images`, stays.
      Test: the cases, among them `err_many_types`, a tuple that doubles 17 times: one error, "written with more than 65536 types", at the sixteenth and none at the seventeenth.
- [ ] `compiler/c/CMakeLists.txt:234-256`: 22 panics of the language that only the bootstrap is asked. Target: those that no `tests/run/panic_*` has become cases, the others go. Test: "number is not a character", "integer overflow" and "division by zero" are each still in a `.out`, and so is each kind of conversion in the list.

