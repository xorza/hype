//! Two runs of the tests side by side.

use std::cmp::Reverse;
use std::fmt::Write as _;

use super::told::Number;
use super::{Row, Sum, by_kind, told_of};

/// What each kind of run took in both, each number that is another with how much more it is, those that took most `after` first.
/// A kind that one of them has not is left out but for its name.
pub fn compared(before: &[Row], after: &[Row]) -> String {
    let (before, after) = (by_kind(before), by_kind(after));
    let mut out = String::new();
    let mut kinds: Vec<_> = after.iter().collect();
    kinds.sort_by_cached_key(|(_, rows)| Reverse(Sum::of(rows.iter().copied()).took));
    for (kind, rows) in kinds {
        let Some(old) = before.get(kind) else {
            writeln!(out, "{kind}: only after\n").unwrap();
            continue;
        };
        let (old, new) = (numbers(old), numbers(rows));
        let gone = old
            .iter()
            .filter(|(name, _)| value_of(&new, name).is_none());
        let names: Vec<&String> = new.iter().chain(gone).map(|(name, _)| name).collect();
        let width = names.iter().map(|name| name.len()).max().unwrap_or(0);
        let width = width.max(kind.len());
        let mut line = |name: &str, before: &str, after: &str, change: &str| {
            writeln!(out, "{name:width$} {before:>12} {after:>12} {change:>8}").unwrap();
        };
        line(kind, "before", "after", "change");
        let mut same_count = 0;
        for name in names {
            let (was, is) = (value_of(&old, name), value_of(&new, name));
            if was == is {
                same_count += 1;
                continue;
            }
            let cell = |number: Option<&Number>| {
                number.map_or_else(|| String::from("-"), |number| number.shown().1)
            };
            let change = was.zip(is).map(|(was, is)| change(was.value, is.value));
            line(
                name,
                &cell(was),
                &cell(is),
                change.as_deref().unwrap_or("-"),
            );
        }
        writeln!(out, "the same: {same_count}\n").unwrap();
    }
    for kind in before.keys().filter(|kind| !after.contains_key(*kind)) {
        writeln!(out, "{kind}: only before\n").unwrap();
    }
    out
}

fn value_of<'n>(numbers: &'n [(String, Number)], name: &str) -> Option<&'n Number> {
    let (_, number) = numbers.iter().find(|(of, _)| of == name)?;
    Some(number)
}

/// All that is known of some runs, by the name that it is shown with.
fn numbers(rows: &[&Row]) -> Vec<(String, Number)> {
    let sum = Sum::of(rows.iter().copied());
    let mut of_process = vec![
        ("runs", sum.runs as u64),
        ("us", u64::try_from(sum.took.as_micros()).unwrap()),
    ];
    if let Some(cost) = sum.cost {
        of_process.push(("cpu_us", u64::try_from(cost.cpu.as_micros()).unwrap()));
        if let Some(bytes) = cost.bytes {
            of_process.push(("read_bytes", bytes.read_bytes));
            of_process.push(("written_bytes", bytes.written_bytes));
            of_process.push(("disk_bytes", bytes.disk_bytes));
        }
    }
    let mut numbers = Vec::new();
    for (name, value) in of_process {
        let number = Number {
            name: String::from(name),
            value,
        };
        numbers.push((number.shown().0, number));
    }
    for (_, told) in told_of(rows.iter().copied()) {
        for number in told.numbers {
            numbers.push((format!("{}: {}", told.of, number.shown().0), number));
        }
    }
    numbers
}

/// How much more it is, in percent.
fn change(before: u64, after: u64) -> String {
    if before == 0 {
        return String::from("-");
    }
    let percent = (after as f64 / before as f64 - 1.0) * 100.0;
    if percent != 0.0 && percent.abs() < 0.05 {
        return String::from(if percent < 0.0 { ">-0.1%" } else { "<+0.1%" });
    }
    format!("{percent:+.1}%")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::tests::row;

    #[test]
    fn each_kind_of_run_is_held_to_itself() {
        let told = |mut row: Row, line: &str| {
            row.told = vec![line.parse().unwrap()];
            row
        };
        let before = [
            told(
                row("a", "/x/hype check a", 0, 4, 2),
                "stage check: us=2000000 blocks=1000 heap_max=5000000 a=3",
            ),
            row("a", "git init", 0, 1, 1),
        ];
        let after = [
            told(
                row("a", "/x/hype check a", 9, 4, 3),
                "stage check: us=2000000 blocks=900 heap_max=5001000 b=4",
            ),
            row("a", "/x/texts tree", 0, 1, 1),
        ];
        let text = compared(&before, &after);
        let lines: Vec<Vec<&str>> = text
            .lines()
            .map(|line| line.split_whitespace().collect())
            .collect();
        assert_eq!(
            lines,
            [
                vec!["hype", "check", "before", "after", "change"],
                vec!["cpu_s", "2.0", "3.0", "+50.0%"],
                vec!["stage", "check:", "blocks", "1000", "900", "-10.0%"],
                vec!["stage", "check:", "heap_max", "MB", "5.0", "5.0", "<+0.1%"],
                vec!["stage", "check:", "b", "-", "4", "-"],
                vec!["stage", "check:", "a", "3", "-", "-"],
                // The runs, their time, the three of their bytes, and the time of the stage.
                vec!["the", "same:", "6"],
                vec![],
                vec!["texts:", "only", "after"],
                vec![],
                vec!["git:", "only", "before"],
                vec![],
            ]
        );
    }

    #[test]
    fn a_change_that_is_there_is_no_zero() {
        for (before, after, text) in [
            (100, 150, "+50.0%"),
            (200, 100, "-50.0%"),
            (100_000, 100_001, "<+0.1%"),
            (100_000, 99_999, ">-0.1%"),
            (0, 5, "-"),
        ] {
            assert_eq!(change(before, after), text);
        }
    }
}
