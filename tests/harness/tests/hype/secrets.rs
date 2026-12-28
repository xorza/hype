//! The machine code of what keeps a secret, which the compiler in Hype alone promises: no branch by what it
//! computes with.

use std::fs;

use harness::{DebugInfo, Executable};

use crate::SCRATCH;
use crate::compiler::hype;
use crate::host::debug_file;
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
        ("package.hon", b"Package(name: \"t.app\")\n"),
        ("src/main.hype", CODE.as_bytes()),
    ];
    let folder = SCRATCH.folder("secrets", &files);
    for target in ["x86_64-linux", "aarch64-linux"] {
        let output = folder.join(target);
        let args = ["build", ".", "--target", target, "--output"];
        let built = hype(&folder, &[&args[..], &[output.to_str().unwrap()]].concat());
        assert_eq!(built, printed(""));
        let file = Executable::read(&fs::read(&output).unwrap());
        let info = DebugInfo::read(&Executable::read(&debug_file(&output, target)));
        let of_main: Vec<_> = info
            .functions
            .iter()
            .filter_map(|function| {
                let name = function.name.strip_prefix("main.")?;
                let code = &file.at(function.addr)[..function.len as usize];
                (name != "main").then(|| (String::from(name), branches(target, code)))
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
