//! What the programs that the tests start take: a line for each, and the tables that sum them up.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::str::FromStr;
use std::time::Duration;

/// What a program took of the machine, with those it started and waited for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    pub cpu: Duration,
    /// `None` where the system tells the time alone.
    pub bytes: Option<Bytes>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bytes {
    /// Of files, pipes and terminals alike.
    pub read_bytes: u64,
    pub written_bytes: u64,
    /// Of files alone, less what was removed before it got to the disk.
    pub disk_bytes: u64,
}

/// One program that a test started. As a text it is a line, with a tab between the fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub test: String,
    /// The program and its arguments, with a space between.
    pub command: String,
    /// Since 1970, as several processes write one file.
    pub begun: Duration,
    pub took: Duration,
    /// `None` where the system does not tell it.
    pub cost: Option<Cost>,
    /// What a compiler tells of itself.
    pub stages: Vec<Stage>,
}

/// One of the stages of a compiler, by the name it has for it, and how long it took: of the processor's time by the one in C.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    pub name: String,
    pub took: Duration,
}

impl Stage {
    /// Takes the lines `stage check: 7 us`, which `--stages` has a compiler end with, from what it said.
    pub fn take_from(said: &mut Vec<u8>) -> Vec<Self> {
        let mut stages = Vec::new();
        while let Some(rest) = said.strip_suffix(b"\n") {
            let start = rest
                .iter()
                .rposition(|byte| *byte == b'\n')
                .map_or(0, |at| at + 1);
            let Some(stage) = Self::of_line(&rest[start..]) else {
                break;
            };
            stages.push(stage);
            said.truncate(start);
        }
        stages.reverse();
        stages
    }

    fn of_line(line: &[u8]) -> Option<Self> {
        let line = str::from_utf8(line).ok()?.strip_prefix("stage ")?;
        let (name, took) = line.split_once(": ")?;
        let took = took.strip_suffix(" us")?.parse().ok()?;
        Some(Self {
            name: String::from(name),
            took: Duration::from_micros(took),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoRow(pub String);

impl fmt::Display for NoRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no line of metrics: {}", self.0)
    }
}

impl fmt::Display for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            test,
            command,
            begun,
            took,
            cost,
            stages,
        } = self;
        write!(f, "{}\t{}\t", begun.as_micros(), took.as_micros())?;
        match cost {
            Some(cost) => write!(f, "{}", cost.cpu.as_micros())?,
            None => f.write_str("-")?,
        }
        match cost.and_then(|cost| cost.bytes) {
            Some(bytes) => write!(
                f,
                "\t{}\t{}\t{}",
                bytes.read_bytes, bytes.written_bytes, bytes.disk_bytes
            )?,
            None => f.write_str("\t-\t-\t-")?,
        }
        f.write_str("\t")?;
        if stages.is_empty() {
            f.write_str("-")?;
        }
        for (nth, Stage { name, took }) in stages.iter().enumerate() {
            let before = if nth == 0 { "" } else { " " };
            write!(f, "{before}{name}={}", took.as_micros())?;
        }
        write!(f, "\t{test}\t{command}")
    }
}

impl FromStr for Row {
    type Err = NoRow;

    fn from_str(line: &str) -> Result<Self, NoRow> {
        let wrong = || NoRow(String::from(line));
        let fields: Vec<&str> = line.split('\t').collect();
        let &[begun, took, cpu, read, written, disk, stages, test, command] = &*fields else {
            return Err(wrong());
        };
        let number = |field: &str| field.parse::<u64>().map_err(|_| wrong());
        let micros = |field: &str| number(field).map(Duration::from_micros);
        let bytes = if [read, written, disk] == ["-"; 3] {
            None
        } else {
            Some(Bytes {
                read_bytes: number(read)?,
                written_bytes: number(written)?,
                disk_bytes: number(disk)?,
            })
        };
        let cost = if cpu == "-" && bytes.is_none() {
            None
        } else {
            Some(Cost {
                cpu: micros(cpu)?,
                bytes,
            })
        };
        let stages = stages.split(' ').filter(|stage| *stage != "-");
        let stages = stages.map(|stage| {
            let (name, took) = stage.split_once('=').ok_or_else(wrong)?;
            Ok(Stage {
                name: String::from(name),
                took: micros(took)?,
            })
        });
        Ok(Self {
            stages: stages.collect::<Result<_, _>>()?,
            test: String::from(test),
            command: String::from(command),
            begun: micros(begun)?,
            took: micros(took)?,
            cost,
        })
    }
}

impl Row {
    fn ended(&self) -> Duration {
        self.begun + self.took
    }

    /// What the runs are told apart by: the program, and of a compiler what it is asked for. All that a test had built are one.
    fn kind(&self) -> String {
        const COMPILERS: [&str; 2] = ["hype", "bootstrap-c"];
        const TOOLS: [&str; 2] = ["interpret", "texts"];
        let mut words = self.command.split(' ');
        let path = words.next().unwrap_or("");
        let Some((_, name)) = path.rsplit_once(['/', '\\']) else {
            // It was looked for by its name, as `git`.
            return String::from(path);
        };
        let name = name.strip_suffix(".exe").unwrap_or(name);
        if !COMPILERS.contains(&name) && !TOOLS.contains(&name) {
            return String::from("what a test built");
        }
        let mut kind = String::from(name);
        if COMPILERS.contains(&name) {
            kind.extend(words.next().map(|asked| format!(" {asked}")));
        }
        // What stands behind it is the program's own.
        let mut words = words.take_while(|&word| word != "--");
        while let Some(word) = words.next() {
            if ["--stdin", "--verify"].contains(&word) {
                write!(kind, " {word}").unwrap();
            } else if word == "--dump" {
                let form = words.next().unwrap_or("");
                write!(kind, " --dump {form}").unwrap();
            }
        }
        kind
    }
}

/// The sum of some runs.
#[derive(Debug, Clone, Copy)]
struct Sum {
    runs: usize,
    begun: Duration,
    ended: Duration,
    took: Duration,
    /// `None` where the system told it of none of them.
    cost: Option<Cost>,
}

impl Sum {
    const NOTHING: Self = Self {
        runs: 0,
        begun: Duration::MAX,
        ended: Duration::ZERO,
        took: Duration::ZERO,
        cost: None,
    };

    fn of<'r>(rows: impl IntoIterator<Item = &'r Row>) -> Self {
        let mut sum = Self::NOTHING;
        for row in rows {
            sum.add(row);
        }
        sum
    }

    fn add(&mut self, row: &Row) {
        self.runs += 1;
        self.begun = self.begun.min(row.begun);
        self.ended = self.ended.max(row.ended());
        self.took += row.took;
        if let Some(cost) = row.cost {
            let sum = self.cost.get_or_insert_default();
            sum.cpu += cost.cpu;
            if let Some(bytes) = cost.bytes {
                let sum = sum.bytes.get_or_insert_default();
                sum.read_bytes += bytes.read_bytes;
                sum.written_bytes += bytes.written_bytes;
                sum.disk_bytes += bytes.disk_bytes;
            }
        }
    }
}

fn sums(rows: &[Row], key: impl Fn(&Row) -> String) -> Vec<(String, Sum)> {
    let mut sums: BTreeMap<String, Sum> = BTreeMap::new();
    for row in rows {
        sums.entry(key(row)).or_insert(Sum::NOTHING).add(row);
    }
    sums.into_iter().collect()
}

/// A number with one digit behind its point, which is not told as zero where it is more.
fn shown(number: f64) -> String {
    if number > 0.0 && number < 0.05 {
        String::from("<0.1")
    } else {
        format!("{number:.1}")
    }
}

fn megabytes(bytes: u64) -> String {
    shown(bytes as f64 / 1e6)
}

const HEAD: [&str; 8] = [
    "from s", "to s", "runs", "time s", "cpu s", "read MB", "write MB", "disk MB",
];

/// The tables of the runs that took most: by program, by test, and the tests that ended last, with how many processors were at work.
pub fn summary(rows: &[Row]) -> String {
    /// Of each table.
    const LINES_MAX: usize = 16;
    const SLICES: u32 = 20;
    if rows.is_empty() {
        return String::from("no program was started\n");
    }
    let all = Sum::of(rows);
    let mut out = String::new();
    let mut table = |title: &str, of: &[(String, Sum)]| {
        let width = of.iter().map(|(name, _)| name.chars().count()).max();
        let width = width.unwrap_or(0).max(title.len());
        write!(out, "{title:width$}").unwrap();
        for head in HEAD {
            write!(out, " {head:>9}").unwrap();
        }
        out.push('\n');
        for (name, sum) in of {
            let cpu = sum.cost.map(|cost| shown(cost.cpu.as_secs_f64()));
            let bytes = sum.cost.and_then(|cost| cost.bytes);
            let of_bytes = |count: fn(Bytes) -> u64| bytes.map(|bytes| megabytes(count(bytes)));
            let told = |cell: Option<String>| cell.unwrap_or_else(|| String::from("-"));
            let cells = [
                shown((sum.begun - all.begun).as_secs_f64()),
                shown((sum.ended - all.begun).as_secs_f64()),
                sum.runs.to_string(),
                shown(sum.took.as_secs_f64()),
                told(cpu),
                told(of_bytes(|bytes| bytes.read_bytes)),
                told(of_bytes(|bytes| bytes.written_bytes)),
                told(of_bytes(|bytes| bytes.disk_bytes)),
            ];
            write!(out, "{name:width$}").unwrap();
            for cell in cells {
                write!(out, " {cell:>9}").unwrap();
            }
            out.push('\n');
        }
        out.push('\n');
    };
    // By the time where the system tells no more.
    let most =
        |(_, sum): &(String, Sum)| std::cmp::Reverse((sum.cost.map(|cost| cost.cpu), sum.took));
    let mut programs = sums(rows, Row::kind);
    programs.sort_by_key(most);
    programs.truncate(LINES_MAX);
    programs.push((String::from("all"), all));
    table("program", &programs);
    let mut tests = sums(rows, |row| row.test.clone());
    tests.sort_by_key(most);
    table("test, the most first", &tests[..tests.len().min(LINES_MAX)]);
    tests.sort_by_key(|(_, sum)| std::cmp::Reverse(sum.ended));
    table("test, the last first", &tests[..tests.len().min(LINES_MAX)]);

    write_stages(rows, &mut out);

    let slice = (all.ended - all.begun).max(Duration::from_micros(1)) / SLICES;
    if all.cost.is_some() {
        write!(
            out,
            "processors at work, each {} s:",
            shown(slice.as_secs_f64())
        )
        .unwrap();
        for nth in 0..SLICES {
            let from = all.begun + slice * nth;
            write!(out, " {}", shown(at_work(rows, from, from + slice))).unwrap();
        }
        out.push('\n');
    }
    out
}

/// The stages of each kind of run in the order that they come in, with what part of its stages each is.
fn write_stages(rows: &[Row], out: &mut String) {
    let mut kinds: BTreeMap<String, Vec<(&str, usize, Duration)>> = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.stages.is_empty()) {
        let stages = kinds.entry(row.kind()).or_default();
        for Stage { name, took } in &row.stages {
            if let Some((_, runs, sum)) = stages.iter_mut().find(|(it, ..)| it == name) {
                *runs += 1;
                *sum += *took;
            } else {
                stages.push((name, 1, *took));
            }
        }
    }
    let sum_of = |stages: &[(&str, usize, Duration)]| -> Duration {
        stages.iter().map(|(.., took)| *took).sum()
    };
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|(_, stages)| std::cmp::Reverse(sum_of(stages)));
    let width = |(kind, stages): &(String, Vec<(&str, usize, Duration)>)| {
        let names = stages.iter().map(|(name, ..)| name.chars().count());
        kind.chars().count() + ": ".len() + names.max().unwrap_or(0)
    };
    let Some(width) = kinds.iter().map(width).max() else {
        return;
    };
    let heads = ("stage", "runs", "time s", "%");
    writeln!(
        out,
        "{:width$} {:>9} {:>9} {:>6}",
        heads.0, heads.1, heads.2, heads.3
    )
    .unwrap();
    for (kind, stages) in &kinds {
        let all = sum_of(stages).as_secs_f64().max(f64::MIN_POSITIVE);
        for (name, runs, took) in stages {
            let took = took.as_secs_f64();
            let (place, took, part) = (
                format!("{kind}: {name}"),
                shown(took),
                shown(took * 100.0 / all),
            );
            writeln!(out, "{place:width$} {runs:>9} {took:>9} {part:>6}").unwrap();
        }
        out.push('\n');
    }
}

/// How many processors the runs kept at work from one moment to another, each as much from its start to its end.
fn at_work(rows: &[Row], from: Duration, to: Duration) -> f64 {
    let share = |row: &Row| {
        let within = row.ended().min(to).saturating_sub(row.begun.max(from));
        let took = row.took.as_secs_f64();
        let cpu = row.cost.unwrap_or_default().cpu.as_secs_f64();
        if took > 0.0 {
            cpu * within.as_secs_f64() / took
        } else {
            0.0
        }
    };
    rows.iter().map(share).sum::<f64>() / (to - from).as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(test: &str, command: &str, begun_s: u64, took_s: u64, cpu_s: u64) -> Row {
        Row {
            test: String::from(test),
            command: String::from(command),
            begun: Duration::from_secs(begun_s),
            took: Duration::from_secs(took_s),
            cost: Some(Cost {
                cpu: Duration::from_secs(cpu_s),
                bytes: Some(Bytes {
                    read_bytes: 1_000_000,
                    written_bytes: 2_500_000,
                    disk_bytes: 10,
                }),
            }),
            stages: Vec::new(),
        }
    }

    fn stage(name: &str, took_us: u64) -> Stage {
        Stage {
            name: String::from(name),
            took: Duration::from_micros(took_us),
        }
    }

    #[test]
    fn what_a_compiler_tells_of_its_stages_is_taken_from_what_it_says() {
        for (said, left, stages) in [
            ("", "", vec![]),
            ("stage load: 7 us", "stage load: 7 us", vec![]),
            ("stage load: 7 us\n", "", vec![stage("load", 7)]),
            (
                "stage a: 1 us\nan error\nstage load: 7 us\nstage check: 80 us\n",
                "stage a: 1 us\nan error\n",
                vec![stage("load", 7), stage("check", 80)],
            ),
            ("stage load: x us\n", "stage load: x us\n", vec![]),
        ] {
            let mut said = Vec::from(said);
            assert_eq!(Stage::take_from(&mut said), stages);
            assert_eq!(said, left.as_bytes());
        }
    }

    #[test]
    fn a_line_is_read_as_it_was_written() {
        let mut with_cost = row("suites::run", "/a/hype build --stdin .", 7, 2, 1);
        with_cost.stages = vec![stage("load", 5), stage("check", 70)];
        let line = "7000000\t2000000\t1000000\t1000000\t2500000\t10\tload=5 check=70\tsuites::run\t/a/hype build --stdin .";
        assert_eq!(with_cost.to_string(), line);
        assert_eq!(line.parse(), Ok(with_cost.clone()));

        let of_time = Row {
            cost: Some(Cost {
                cpu: Duration::from_secs(1),
                bytes: None,
            }),
            ..with_cost.clone()
        };
        let line = "7000000\t2000000\t1000000\t-\t-\t-\tload=5 check=70\tsuites::run\t/a/hype build --stdin .";
        assert_eq!(of_time.to_string(), line);
        assert_eq!(line.parse(), Ok(of_time));

        let without = Row {
            cost: None,
            stages: Vec::new(),
            ..with_cost
        };
        let line = "7000000\t2000000\t-\t-\t-\t-\t-\tsuites::run\t/a/hype build --stdin .";
        assert_eq!(without.to_string(), line);
        assert_eq!(line.parse(), Ok(without));

        for wrong in [
            "",
            "1	2	3	4	5	6	-	a",
            "1	2	-	4	5	6	-	a	b",
            "1	2	3	4	-	6	-	a	b",
            "x	2	-	-	-	-	-	a	b",
            "1	2	-	-	-	-	load	a	b",
        ] {
            assert_eq!(wrong.parse::<Row>(), Err(NoRow(String::from(wrong))));
        }
    }

    #[test]
    fn a_run_is_of_the_kind_that_its_command_says() {
        for (command, kind) in [
            (
                "/b/hype build --verify --target x86_64-linux a",
                "hype build --verify",
            ),
            (
                "C:\\b\\hype.exe check --dump mir --stdin .",
                "hype check --dump mir --stdin",
            ),
            ("/b/hype", "hype"),
            ("/b/bootstrap-c build a", "bootstrap-c build"),
            (
                "/b/interpret --target x86_64-linux a -- --verify",
                "interpret",
            ),
            ("/b/texts tree", "texts"),
            ("/b/build/x86_64-linux/arrays 7", "what a test built"),
            ("git init", "git"),
        ] {
            assert_eq!(row("a", command, 0, 1, 1).kind(), kind, "{command}");
        }
    }

    #[test]
    fn the_tables_sum_up_the_runs() {
        assert_eq!(summary(&[]), "no program was started\n");
        let rows = [
            row("b", "/x/hype check a", 10, 4, 8),
            row("a", "/x/hype check b", 12, 8, 2),
            row("b", "git init", 11, 1, 1),
        ];
        let text = summary(&rows);
        let tables: Vec<Vec<Vec<&str>>> = text
            .split("\n\n")
            .map(|table| {
                let lines = table.lines();
                lines
                    .map(|line| line.split_whitespace().collect())
                    .collect()
            })
            .collect();
        // From the first start, at 10 s.
        assert_eq!(
            tables[0][1..],
            [
                vec![
                    "hype", "check", "0.0", "10.0", "2", "12.0", "10.0", "2.0", "5.0", "<0.1"
                ],
                vec!["git", "1.0", "2.0", "1", "1.0", "1.0", "1.0", "2.5", "<0.1"],
                vec![
                    "all", "0.0", "10.0", "3", "13.0", "11.0", "3.0", "7.5", "<0.1"
                ],
            ]
        );
        let b = vec!["b", "0.0", "4.0", "2", "5.0", "9.0", "2.0", "5.0", "<0.1"];
        let a = vec!["a", "2.0", "10.0", "1", "8.0", "2.0", "1.0", "2.5", "<0.1"];
        assert_eq!(tables[1][1..], [b.clone(), a.clone()]);
        assert_eq!(tables[2][1..], [a, b]);
        assert!(!text.contains("stage"), "{text}");
        // 8 s of `check a` in 4 s are 2 at once, 1 s of `git init` in 1 s is 1 more, and 2 s of `check b` in 8 s are 0.2.
        let at_work =
            "processors at work, each 0.5 s: 2.0 2.0 3.0 3.0 2.2 2.2 2.2 2.2 0.2 0.2 0.2 0.2";
        assert!(text.contains(at_work), "{text}");
    }

    #[test]
    fn what_the_system_did_not_tell_is_no_zero() {
        let mut untold = row("a", "git init", 0, 1, 1);
        untold.cost = None;
        let text = summary(&[untold]);
        let line = text.lines().find(|line| line.starts_with("git")).unwrap();
        let cells: Vec<_> = line.split_whitespace().collect();
        assert_eq!(cells, ["git", "0.0", "1.0", "1", "1.0", "-", "-", "-", "-"]);
        assert!(!text.contains("processors"), "{text}");
    }

    #[test]
    fn the_stages_of_a_kind_of_run_are_summed_up() {
        let mut rows = [
            row("a", "/x/hype check a", 0, 1, 1),
            row("a", "/x/hype check b", 0, 1, 1),
        ];
        rows[0].stages = vec![stage("load", 1_000_000), stage("check", 2_000_000)];
        rows[1].stages = vec![stage("load", 1_000_000)];
        let text = summary(&rows);
        let (_, table) = text.split_once("\nstage").unwrap();
        let table = table.lines().skip(1).take_while(|line| !line.is_empty());
        let widths: Vec<usize> = table.map(str::len).collect();
        assert_eq!(widths, ["hype check: check".len() + 27; 2]);
        let lines = text
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>());
        let lines: Vec<_> = lines.filter(|line| line.contains(&"check:")).collect();
        assert_eq!(
            lines,
            [
                ["hype", "check:", "load", "2", "2.0", "50.0"],
                ["hype", "check:", "check", "1", "2.0", "50.0"],
            ]
        );
    }
}
