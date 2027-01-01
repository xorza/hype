//! The shaders of the suite `spirv`, held to SPIR-V's own rules by the
//! [validator](https://github.com/KhronosGroup/SPIRV-Tools) of its makers.

use std::env::consts::OS;
use std::fs;
use std::process::Command;

use harness::{Suite, cases_folder, repository};

use crate::SCRATCH;
use crate::compiler::hype;
use crate::run::{End, output_of};

const MAGIC: u32 = 0x0723_0203;

/// The words of each shader that `text`, a dump, has: a line for its path, one for the words before its instructions, and one
/// for each of those, its number, its name and the words after it.
fn shaders(text: &str) -> Vec<(&str, Vec<u32>)> {
    let mut all: Vec<(&str, Vec<u32>)> = Vec::new();
    for line in text.lines() {
        let mut parts = line.split(' ');
        let first = parts.next().unwrap();
        let Some(name) = parts.next() else {
            all.push((first, vec![MAGIC]));
            continue;
        };
        let shader = &mut all.last_mut().unwrap().1;
        let words: Vec<u32> = parts.map(|word| word.parse().unwrap()).collect();
        if name != "Head" {
            let code: u32 = first.parse().unwrap();
            shader.push((u32::try_from(words.len() + 1).unwrap() << 16) | code);
        }
        shader.extend(words);
    }
    all
}

/// The packages of the repository that have shaders in Hype.
const PACKAGES: &[&str] = &["library/gpu/tests/numbers"];

/// Holds each shader of the dump `text`, of what `of` names, to the validator, and gives how many there are.
fn hold(of: &str, text: &str) -> usize {
    let all = shaders(text);
    for (name, words) in &all {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let folder = SCRATCH.folder("validator", &[("shader.spv", &bytes)]);
        let mut command = Command::new("spirv-val");
        // The layout that `GpuData` has, which each device of Vulkan 1.4 takes.
        let args = [
            "--target-env",
            "vulkan1.4",
            "--scalar-block-layout",
            "shader.spv",
        ];
        let run = output_of(command.args(args).current_dir(&folder), b"");
        let said = String::from_utf8_lossy(&run.stderr);
        assert_eq!(run.end, End::Status(0), "{of}, {name}: {said}");
    }
    all.len()
}

/// What is expected of each case, which the compiler is held to, so nothing is compiled here.
#[test]
#[ignore = "runs SPIR-V's validator, which CI has on Linux"]
fn each_shader_is_valid() {
    if OS != "linux" {
        return;
    }
    let mut count = 0;
    for entry in fs::read_dir(cases_folder().join(Suite::Spirv.name())).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension == "spirv")
        {
            count += hold(
                &path.display().to_string(),
                &fs::read_to_string(&path).unwrap(),
            );
        }
    }
    assert!(count > 0);
}

/// A library's `@instruction` is its own text, which no case has.
#[test]
#[ignore = "runs SPIR-V's validator, which CI has on Linux"]
fn each_shader_of_the_repository_is_valid() {
    if OS != "linux" {
        return;
    }
    for package in PACKAGES {
        let run = hype(&repository(), &["check", "--dump", "spirv", package]);
        assert_eq!(run.end, End::Status(0), "{package}: {}", run.stderr);
        assert!(hold(package, &run.stdout) > 0);
    }
}
