//! What a compiler tells of itself by `--metrics`.

use std::fmt;
use std::str::FromStr;

use super::{NoRow, megabytes, shown};

/// One line of it, as `stage check: us=7 blocks=3`: what it is of, and numbers by their names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub of: String,
    pub numbers: Vec<Number>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number {
    /// It ends in its unit, `us` or `bytes`, or in `max`, which is bytes too, and is a count otherwise.
    pub name: String,
    pub value: u64,
}

impl Told {
    /// Takes the lines that `--metrics` has a compiler end with from what it said.
    pub fn take_from(said: &mut Vec<u8>) -> Vec<Self> {
        let mut told = Vec::new();
        while let Some(rest) = said.strip_suffix(b"\n") {
            let start = rest
                .iter()
                .rposition(|byte| *byte == b'\n')
                .map_or(0, |at| at + 1);
            let line = str::from_utf8(&rest[start..]).ok();
            let Some(line) = line.and_then(|line| line.parse().ok()) else {
                break;
            };
            told.push(line);
            said.truncate(start);
        }
        told.reverse();
        told
    }

    /// The stage it is of.
    pub fn stage(&self) -> Option<&str> {
        self.of.strip_prefix("stage ")
    }

    pub fn number(&self, name: &str) -> Option<u64> {
        let number = self.numbers.iter().find(|number| number.name == name)?;
        Some(number.value)
    }

    /// Adds another run's line of the same.
    pub fn add(&mut self, other: &Self) {
        for Number { name, value } in &other.numbers {
            match self.numbers.iter_mut().find(|number| number.name == *name) {
                Some(sum) if sum.is_max() => sum.value = sum.value.max(*value),
                Some(sum) => sum.value += value,
                None => self.numbers.push(Number {
                    name: name.clone(),
                    value: *value,
                }),
            }
        }
    }
}

impl Number {
    fn is_max(&self) -> bool {
        self.name.ends_with("_max")
    }

    /// Its name with the unit that it is shown in, and the number in that.
    pub fn shown(&self) -> (String, String) {
        let Self { name, value } = self;
        if let Some(name) = name.strip_suffix("us") {
            let name = if name.is_empty() { "time_" } else { name };
            return (format!("{name}s"), shown(*value as f64 / 1e6));
        }
        if self.is_max() || name.ends_with("bytes") {
            return (format!("{name} MB"), megabytes(*value));
        }
        (name.clone(), value.to_string())
    }
}

impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.of)?;
        for Number { name, value } in &self.numbers {
            write!(f, " {name}={value}")?;
        }
        Ok(())
    }
}

impl FromStr for Told {
    type Err = NoRow;

    fn from_str(line: &str) -> Result<Self, NoRow> {
        let told = || {
            let (of, numbers) = line.split_once(": ")?;
            if !of.starts_with("stage ") && !["programs", "files", "process"].contains(&of) {
                return None;
            }
            let numbers = numbers.split(' ').map(|number| {
                let (name, value) = number.split_once('=')?;
                Some(Number {
                    name: String::from(name),
                    value: value.parse().ok()?,
                })
            });
            Some(Self {
                of: String::from(of),
                numbers: numbers.collect::<Option<_>>()?,
            })
        };
        told().ok_or_else(|| NoRow(String::from(line)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_compiler_tells_of_itself_is_taken_from_what_it_says() {
        let told = |line: &str| line.parse::<Told>().unwrap();
        for (said, left, lines) in [
            ("", "", vec![]),
            ("files: opened=7", "files: opened=7", vec![]),
            ("files: opened=7\n", "", vec!["files: opened=7"]),
            (
                "stage a: us=1\nan error\nstage load: us=7 blocks=2\nprocess: memory_max=9\n",
                "stage a: us=1\nan error\n",
                vec!["stage load: us=7 blocks=2", "process: memory_max=9"],
            ),
            ("stage load: us=x\n", "stage load: us=x\n", vec![]),
            ("stage load: us\n", "stage load: us\n", vec![]),
            ("a.hype: us=1\n", "a.hype: us=1\n", vec![]),
        ] {
            let mut said = Vec::from(said);
            let lines: Vec<Told> = lines.into_iter().map(told).collect();
            assert_eq!(Told::take_from(&mut said), lines);
            assert_eq!(said, left.as_bytes());
        }
        assert_eq!(
            told("stage load: us=7 blocks=2"),
            Told {
                of: String::from("stage load"),
                numbers: vec![
                    Number {
                        name: String::from("us"),
                        value: 7,
                    },
                    Number {
                        name: String::from("blocks"),
                        value: 2,
                    },
                ],
            }
        );
    }

    #[test]
    fn the_most_of_two_runs_is_no_sum() {
        let mut sum: Told = "stage load: us=7 heap_max=20".parse().unwrap();
        sum.add(&"stage load: us=5 heap_max=30 blocks=4".parse().unwrap());
        sum.add(&"stage load: us=1 heap_max=10".parse().unwrap());
        assert_eq!(sum.to_string(), "stage load: us=13 heap_max=30 blocks=4");
    }

    #[test]
    fn a_number_is_shown_in_its_unit() {
        for (name, value, unit, text) in [
            ("us", 2_500_000, "time_s", "2.5"),
            ("cpu_us", 400_000, "cpu_s", "0.4"),
            ("read_bytes", 10, "read_bytes MB", "<0.1"),
            ("heap_max", 3_000_000, "heap_max MB", "3.0"),
            ("blocks", 1_234, "blocks", "1234"),
        ] {
            let number = Number {
                name: String::from(name),
                value,
            };
            assert_eq!(number.shown(), (String::from(unit), String::from(text)));
        }
    }
}
