//! The machine code of what keeps a secret, which the compiler in Hype alone promises: no branch by what it
//! computes with.

use std::fs;
use std::ops::Range;

use crate::SCRATCH;
use crate::compiler::hype;
use crate::run::printed;

/// Each but the last is made of what `compiler/hype/ir/AGENTS.md` names, over values in registers alone.
const CODE: &str = "\
@cold fn chosen(mask: u64, a: u64, b: u64) -> u64 { b ^ (mask & (a ^ b)) }

@cold fn swapped(mask: u64, a: u64, b: u64) -> (a: u64, b: u64) {
    let turned = mask & (a ^ b)
    (a: a ^ turned, b: b ^ turned)
}

@cold fn is_same(a: u64, b: u64) -> u64 {
    let other = a ^ b
    1 ^ (other | 0_u64.wrapping_sub(other)) >> 63
}

@cold fn is_less(a: u64, b: u64) -> bool { a < b }

@cold fn summed(a: u64, b: u64, c: u64) -> (high: u64, low: u64) {
    let (high:, low:) = a.mul_wide(b)
    let sum = low.wrapping_add(c)
    (high: high.wrapping_add((low & c | (low | c) & !sum) >> 63), low: sum)
}

@cold fn branched(a: u64, b: u64, c: u64) -> u64 { if a < b { a.wrapping_mul(c) } else { b ^ c } }

fn main() {
    let (a:, b:) = swapped(1, 2, 3)
    let (high:, low:) = summed(a, b, 5)
    if is_less(high, low) && chosen(a, high, low) == is_same(a, b) && branched(a, b, 1) == 0 { loop { } }
}
";

/// The word of `bytes` of `file` at `at`.
fn number(file: &[u8], at: usize, bytes: usize) -> usize {
    let mut word = [0; 8];
    word[..bytes].copy_from_slice(&file[at..at + bytes]);
    usize::from_le_bytes(word)
}

/// Where the code of each function is in an ELF file of 64 bits, by its name.
fn functions(file: &[u8]) -> Vec<(String, Range<usize>)> {
    // The table of the sections, 64 bytes each: a type at 4, an address at 16, a place at 24, a size at 32
    // and the section of its names at 40.
    let sections = number(file, 40, 8);
    let section = |nth: usize| sections + 64 * nth;
    let symbols = (0..number(file, 60, 2))
        .map(section)
        .find(|&at| number(file, at + 4, 4) == 2)
        .expect("the file has symbols");
    let names = number(file, section(number(file, symbols + 40, 4)) + 24, 8);
    let start = number(file, symbols + 24, 8);
    let count = number(file, symbols + 32, 8) / 24;
    let mut found = Vec::new();
    for at in (0..count).map(|nth| start + 24 * nth) {
        if file[at + 4] & 0xf != 2 {
            continue;
        }
        let name = &file[names + number(file, at, 4)..];
        let name = &name[..name.iter().position(|&byte| byte == 0).unwrap()];
        let of = section(number(file, at + 6, 2));
        let place = number(file, at + 8, 8) - number(file, of + 16, 8) + number(file, of + 24, 8);
        found.push((
            String::from_utf8(name.to_vec()).unwrap(),
            place..place + number(file, at + 16, 8),
        ));
    }
    found
}

/// Whether a branch by a condition may be in the code: on x86-64 whether its bytes are, which the code here
/// has for nothing else.
fn branches(target: &str, code: &[u8]) -> bool {
    if target == "x86_64-linux" {
        return code.iter().any(|byte| matches!(byte, 0x70..=0x7f))
            || code
                .windows(2)
                .any(|two| two[0] == 0x0f && matches!(two[1], 0x80..=0x8f));
    }
    let (words, rest) = code.as_chunks();
    assert!(rest.is_empty());
    words.iter().any(|word| {
        let kind = u32::from_le_bytes(*word) >> 24;
        // `b.cond`, then `cbz`, `cbnz`, `tbz` and `tbnz`.
        kind == 0x54 || matches!(kind & 0x7f, 0x34..=0x37)
    })
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_secret_is_branched_by_nowhere() {
    let files: [(&str, &[u8]); 2] = [
        ("package.hype", b"name = \"t.app\"\n"),
        ("src/main.hype", CODE.as_bytes()),
    ];
    let folder = SCRATCH.folder("secrets", &files);
    for target in ["x86_64-linux", "aarch64-linux"] {
        let output = folder.join(target);
        let args = ["build", ".", "--target", target, "--output"];
        let built = hype(&folder, &[&args[..], &[output.to_str().unwrap()]].concat());
        assert_eq!(built, printed(""));
        let file = fs::read(&output).unwrap();
        let of_main: Vec<_> = functions(&file)
            .into_iter()
            .filter_map(|(name, code)| {
                let name = name.strip_prefix("main.")?;
                (name != "main").then(|| (String::from(name), branches(target, &file[code])))
            })
            .collect();
        let mut names: Vec<_> = of_main.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        let all = [
            "branched", "chosen", "is_less", "is_same", "summed", "swapped",
        ];
        assert_eq!(names, all, "{target}");
        for (name, is_branched) in &of_main {
            assert_eq!(*is_branched, name == "branched", "{target}: {name}");
        }
    }
}
