# SQLite

`hype.sqlite`: a database in a file, by the C library. The facts are [here](../research/2026-12-26-sqlite-watch-folders-archives.md#sqlite), and binding by names and reading into structs were tried.

## Why

It is what a program keeps more than a page of its own data in. Its C interface has some 290 functions, defaults that its own documents advise against, and a dozen ways to lose a row unseen.

## What it looks like

```
@derive(Row)
struct Person { id: i64, name: String, height: Option<f64> }

let people = Database.open{Sqlite}(heap, "people.db", DatabaseOptions())?
defer people.close{Sqlite}()
people.migrate{Sqlite, Tasks}(&[
    "CREATE TABLE person (id INTEGER PRIMARY KEY, name TEXT NOT NULL, height REAL) STRICT",
]).await()?

people.change{Sqlite, Tasks}(|c| {
    c.run{Sqlite}("INSERT INTO person (name, height) VALUES (:name, :height)", &(name:, height: 1.8_f64))?;
    c.run{Sqlite}("DELETE FROM person WHERE id = :id", &(id:))
}).await()?

let tall: Vec<Person> = people.read{Sqlite, Tasks}(|c| {
    c.rows{Sqlite}(heap, "SELECT id, name, height FROM person WHERE height > :least", &(least: 1.7_f64))
}).await()?
```

## The library

```
@must_close
export struct Database { … }                                       // shared by tasks
impl Database {
    export fn open{Sqlite}(heap: Heap, path: &Str, options: DatabaseOptions) -> Result<Database, SqliteError> from Sqlite
    /// A transaction that writes: kept where `job` gives `Ok`, and undone else.
    export async fn change<R: Send, E: From<SqliteError> + Send>{Sqlite, Tasks}(self: &Self, job: &mut fn{dyn Sqlite}(&Connection) -> Result<R, E> + Send) -> Result<R, E>
    /// One state of the database, whatever is written meanwhile.
    export async fn read<R: Send, E: From<SqliteError> + Send>{Sqlite, Tasks}(self: &Self, job: &mut fn{dyn Sqlite}(&Connection) -> Result<R, E> + Send) -> Result<R, E>
    /// Runs each step that this file has not had yet.
    export async fn migrate{Sqlite, Tasks}(self: &Self, steps: &[&Str]) -> Result<(), SqliteError>
    export fn close{Sqlite}(self: Self)
}

@must_close
export struct Connection { … }                                     // one thread's, with no task
impl Connection {
    export fn open{Sqlite}(…)  export fn in_memory{Sqlite}(heap: Heap)  export fn close{Sqlite}(self: Self)
    export fn change{Sqlite}(…)  export fn read{Sqlite}(…)  export fn migrate{Sqlite}(…)   // as above, with no `async`
    export fn run<P>{Sqlite}(self: &Self, sql: &Str, values: &P) -> Result<Ran, SqliteError>       // Ran: rows changed, id of the last
    export fn rows<T: Row, P>{Sqlite}(self: &Self, heap: Heap, sql: &Str, values: &P) -> Result<Vec<T>, SqliteError>
    export fn row<T: Row, P>{Sqlite}(self: &Self, heap: Heap, sql: &Str, values: &P) -> Result<Option<T>, SqliteError>
    export fn each<T: Row, P>{Sqlite}(self: &Self, heap: Heap, sql: &Str, values: &P, give: &mut fn(T) -> Result<(), SqliteError>) -> …
}

export trait Row { … }          // `@derive`: each column to the field of its name
export trait Value { … }        // i8…i64, u8…u32, bool, f64, String, &Str, Vec<u8>, &[u8], Option, Time, Date, DateTime, Uuid, an enum by `@derive`
export enum SqliteError { NoLibrary, WrongLibrary(version), Busy, Constraint(kind, text), BadSql(text, at), BadColumn(name, why),
    BadValue(name, why), Full, NotADatabase, Corrupt, Io(text), Stopped, Other(code, text) }
export effect Sqlite { … }
```

## Decided

**The library behind it**

- **It is a build of our own that lies beside the program**, one version on every machine, as .NET and Dart's [`sqlite3`](https://github.com/simolus3/sqlite3.dart/blob/main/sqlite3/doc/hook.md) have it by default. Refused: the system's, which on macOS has a bug that can corrupt a file and on Windows a number that does not say what it holds; the system's
  where none lies there, by which one program behaves in two ways. Cost: a program is two files, 1.6 to 1.9 MB more, and on Linux it is started by a C library's loader.
- **The package names it by address and hash**, by [`files`](package-files.md), so `hype build` puts it there and the repository does not grow.
- **CI builds it from SQLite's own source, whose hash the build states**, for the six targets, and puts it on a release of this repository, `sqlite-3.55.0`. SQLite itself gives a built library for Windows alone, and in a zip. Refused: the builds of Dart's package, which has none for musl, and by which somebody else's machine is trusted for every program here.
- **It is loaded as the program runs, from beside the executable and from nowhere else**, so one that is missing is `NoLibrary`, where an `extern` would keep the program from starting. Each function is declared once for the three systems, as Vulkan's are. One of another version, as is left behind by an update, is `WrongLibrary`.
- **An effect of its own, `Sqlite`**, as the library opens files past `Fs`, and a signature shall say so. Each method of a `Database` and of a `Connection` uses it, those of one `in_memory` too, as they ask the library that was loaded, and [a handle hides nothing from a signature](../DESIGN.md#side-effects). What waits for a thread uses `Tasks`
  beside it. A test opens `in_memory`. Refused: `change{Sqlite}` alone, with nothing at the calls in its closure, by which a function that is given a `&Connection` writes a file and its signature does not say so. Cost: a mark at each `c.run`.

**What is asked and given**

- **A value goes in by its name and never into the text**: `:name` is the field `name` of a tuple or a struct. A parameter with no field is an error, and so is a field with no parameter. Refused: `?` and `?1`, which are counted by hand; text made of `${…}`, which the documentation warns of, as nothing can refuse it.
- **A row is a struct by `@derive(Row)`, by the names of its columns.** A column with no field, a field with no column and no default, and a name that stands twice are errors, found before the first row. One column alone is read as a `Value`.
- **A column gives the type it holds, or an error.** `NULL` goes into an `Option` alone, a number too large for the field is `BadColumn`, and a text is never read as a number. SQLite's own functions turn each into 0 unseen.
- **There is no `Value` for `u64`, and a NaN is an error**, as SQLite has no place for the one and stores `NULL` for the other.
- **A `Time` is a text with nine digits after the second**, `2026-12-26T09:30:00.000000000Z`, so times sort as they are and SQLite's own functions read them. A `DateTime` is the same with no `Z`, and a [`Date`](time-zones.md) its day, `2026-12-26`. A `Uuid` is its 16 bytes, an enum its variant's name.
- **A statement is one**: what stands after its `;` is an error. A step of `migrate` may hold several.
- **Prepared statements are kept by their text**, 64 for a connection, and the one that was not used longest goes. Refused: a `Statement` that the program closes, a second way for the same speed.

**Transactions and threads**

- **`change` is `BEGIN IMMEDIATE`**, which waits for its turn, where one that starts by reading fails at its first write and no timeout helps. **`read` cannot write.** Neither is called in the other, which is a panic.
- **`Database` has one connection that writes and up to four that read**, on the threads of `Tasks.blocking`, as GRDB's pool and SQLite's own rule have it. Those that change wait in line for each other as tasks do, not in SQLite.
- **That one connection does each checkpoint, and is closed last**, so no reader waits for one.
- **WAL, and 5 s of waiting for another program.** WAL needs all who use the file on one machine, and the documentation says so.
- **`synchronous = FULL`**: what `change` gave `Ok` for is there after a power cut. That is 0.9 ms a commit here, and `NORMAL` takes 8 µs and may lose the last ones. `DatabaseOptions` has the choice. On macOS `fullfsync` is on beside it, as `fsync` alone does not reach the disk there.
- **Built in**: foreign keys and the defensive flag on, double quotes as text off, and a schema may not call functions that are not known to be safe. Checks of a page's cells are turned on as a file is opened. Each is SQLite's own advice, and none is an option. With them come full-text search, `FTS5`, and the functions for mathematics.

**Left out**

- **No SQL is made or checked by the library.** It is checked at its first run, so a test that runs each statement once finds what is wrong. Refused: a builder of queries, another language to learn; a check as the program is compiled, which needs a parser of SQL or a database there.
- **Until a program needs one**: functions of the program's own, a hook for changes, a blob that is read in pieces, backups, extensions.

## The plan

1. **The library**: a script that builds it for a target from the pinned source, a job of CI that runs it for the six and makes the release, and the entries in the manifest. It comes after [`files`](package-files.md). Each build is opened on its own system and asked for its version and its options.
2. **The loader, `Connection`, `run`, `rows`, `row` and `each`.** Tests in memory: each type at both ends of its range and past them, `NULL`, NaN, a text with a zero byte, text that is not UTF-8, each error by its case, the 65th statement.
3. **`change`, `read` and `migrate`.** Tests on a file: an error undoes all; two programs that write; a step that fails; a file from a newer program, which is an error.
4. **`Database`.** Tests: a reader sees one state while another writes; 100 tasks add to one number; a stop while waiting in line; the order of closing.
5. **An example**, a small server that keeps what it is sent, and benches of a row in and out.
