//! What an executable asks the processor as it starts, which the compiler in Hype alone writes: the check's own
//! code is run on made-up answers, written over the instructions that ask.

use std::env::consts::{ARCH, OS};
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;
use std::{fs, slice};

use crate::SCRATCH;
use crate::compiler::hype;
use crate::host::{HOST, executable_name};
use crate::run::{End, LIMIT, Run, gave, printed, run_of, try_output_of};

/// An instruction that asks, by its bytes, with the bytes that give an answer in its place.
struct Question {
    asked: Vec<u8>,
    /// What comes before a made-up answer, of 32 bits.
    given: &'static [u8],
}

/// Something the processor lacks: the bits of an answer that are not set.
struct Lack {
    question: usize,
    bits: u32,
}

/// `mov eax, leaf`, or `xor eax, eax` for 0, `xor ecx, ecx` and `cpuid`, whose answer goes by the instruction `given`.
fn cpuid(leaf: u32, given: &'static [u8]) -> Question {
    let mut asked = if leaf == 0 {
        vec![0x31, 0xc0]
    } else {
        let mut asked = vec![0xb8];
        asked.extend(leaf.to_le_bytes());
        asked
    };
    asked.extend([0x31, 0xc9, 0x0f, 0xa2]);
    Question { asked, given }
}

/// `file` with `answers` in the place of what is asked.
fn answered(file: &[u8], questions: &[Question], answers: &[u32]) -> Vec<u8> {
    let mut file = file.to_vec();
    for (question, answer) in questions.iter().zip(answers) {
        let is_asked = |bytes: &[u8]| bytes == question.asked;
        let mut places = file.windows(question.asked.len());
        let at = places.position(is_asked).expect("the program asks this");
        assert!(!places.any(is_asked), "a question is asked twice");
        let place = &mut file[at..at + question.asked.len()];
        if ARCH == "x86_64" {
            // `nop`
            place.fill(0x90);
            let (given, rest) = place.split_at_mut(question.given.len());
            given.copy_from_slice(question.given);
            rest[..4].copy_from_slice(&answer.to_le_bytes());
        } else {
            // `movz x11, #answer`
            assert!(*answer < 1 << 16);
            place.copy_from_slice(&(0xd280_000b_u32 | (answer << 5)).to_le_bytes());
        }
    }
    file
}

/// What the executable `file` gives, once written to `path` over that of the program.
fn run(path: &Path, file: &[u8]) -> Run {
    fs::write(path, file).unwrap();
    // A process another test starts holds the file open for writing until it runs its own program.
    for _ in 0..100 {
        match try_output_of(&mut Command::new(path), b"", LIMIT) {
            Ok(output) => return run_of(output),
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy => {
                sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("{}: {error}", path.display()),
        }
    }
    panic!("{} is held open", path.display());
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_says_what_processor_it_needs() {
    const EAX: &[u8] = &[0xb8];
    const EBX: &[u8] = &[0xbb];
    const ECX: &[u8] = &[0xb9];
    let (line, questions, lacks) = match (ARCH, OS) {
        ("x86_64", _) => {
            // `xor ecx, ecx` and `xgetbv`
            let xgetbv = vec![0x31, 0xc9, 0x0f, 0x01, 0xd0];
            let questions = vec![
                cpuid(1, ECX),
                cpuid(7, EBX),
                cpuid(0x8000_0001, ECX),
                Question {
                    asked: xgetbv,
                    given: EAX,
                },
            ];
            // SSE3, PCLMULQDQ, SSSE3, FMA, CMPXCHG16B, SSE4.1, SSE4.2, MOVBE, POPCNT, AES, OSXSAVE, AVX and
            // F16C; BMI1, AVX2 and BMI2; LAHF and LZCNT; the registers of 16 bytes and of 32.
            let parts: [&[u32]; 4] = [
                &[0, 1, 9, 12, 13, 19, 20, 22, 23, 25, 27, 28, 29],
                &[3, 5, 8],
                &[0, 5],
                &[1, 2],
            ];
            let mut lacks = Vec::new();
            for (question, parts) in parts.iter().enumerate() {
                let bits = parts.iter().map(|part| 1 << part);
                lacks.extend(bits.map(|bits| Lack { question, bits }));
            }
            (
                "this program needs an x86-64-v3 processor with AES: Intel since Haswell, AMD since Excavator\n",
                questions,
                lacks,
            )
        }
        ("aarch64", "linux") => {
            // `ldr x11, [x2, #8]`
            let questions = vec![Question {
                asked: 0xf940_044b_u32.to_le_bytes().to_vec(),
                given: &[],
            }];
            // AES, PMULL, the atomics, and the floats of 16 bits by themselves and in vectors.
            let lacks = [3, 4, 8, 9, 10].map(|bit| Lack {
                question: 0,
                bits: 1 << bit,
            });
            (
                "this program needs an ARMv8.1 processor that computes on 16-bit floats and has AES, as the Neoverse N1\n",
                questions,
                Vec::from(lacks),
            )
        }
        _ => return,
    };
    let files: [(&str, &[u8]); 2] = [
        ("package.hon", b"Package(name: \"t.app\")\n"),
        ("src/main.hype", b"fn main() { }\n"),
    ];
    let folder = SCRATCH.folder("processor", &files);
    let path = folder.join(executable_name("app", *HOST));
    let output = path.to_str().unwrap();
    assert_eq!(
        hype(&folder, &["build", ".", "--output", output]).end,
        End::Status(0)
    );
    let file = fs::read(&path).unwrap();
    // The bits each answer needs, and those alone.
    let mut all = vec![0; questions.len()];
    for lack in &lacks {
        all[lack.question] |= lack.bits;
    }
    assert_eq!(run(&path, &answered(&file, &questions, &all)), printed(""));
    let refused = gave(101, "", line);
    for lack in &lacks {
        let mut answers = all.clone();
        answers[lack.question] = !lack.bits & if ARCH == "x86_64" { !0 } else { 0xffff };
        let given = run(&path, &answered(&file, &questions, &answers));
        assert_eq!(given, refused, "{}: {:#x}", lack.question, lack.bits);
    }
    if ARCH == "x86_64" {
        // A processor whose last leaf is 6 has no answer to the seventh.
        for (last, expected) in [(6, &refused), (7, &printed(""))] {
            let mut file = answered(&file, &questions, &all);
            file = answered(&file, slice::from_ref(&cpuid(0, EAX)), &[last]);
            assert_eq!(run(&path, &file), *expected, "{last}");
        }
    }
}
