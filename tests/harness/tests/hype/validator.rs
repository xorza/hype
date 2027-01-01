//! The shaders that the compiler writes, held to SPIR-V's own rules by the
//! [validator](https://github.com/KhronosGroup/SPIRV-Tools) of its makers, and to Metal's language by a Mac.

use std::env::consts::OS;
use std::fs;
use std::process::Command;

use harness::{Suite, cases_folder, repository};

use crate::SCRATCH;
use crate::compiler::hype;
use crate::run::{End, output_of};

const MAGIC: u32 = 0x0723_0203;

/// The words of each shader that `text`, a dump, has: a line for its path, one for the words before its instructions, one
/// for each of those, its number, its name and the words after it, and one for what each of its checks says.
fn shaders(text: &str) -> Vec<(&str, Vec<u32>)> {
    let mut all: Vec<(&str, Vec<u32>)> = Vec::new();
    for line in text.lines() {
        let mut parts = line.split(' ');
        let first = parts.next().unwrap();
        if first == "check" {
            continue;
        }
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

/// What the text of each shader for Metal starts with.
const START: &str = "#include <metal_stdlib>";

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

/// The dumps of the cases that end in `extension`, which the compiler is held to, so nothing is compiled for them.
fn expected(extension: &str) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for entry in fs::read_dir(cases_folder().join(Suite::Spirv.name())).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|found| found == extension) {
            let text = fs::read_to_string(&path).unwrap();
            all.push((path.display().to_string(), text));
        }
    }
    assert!(!all.is_empty());
    all
}

/// Those of the repository's packages in the form `dump`: a library's `@instruction` is its own text, which no case has.
fn of_packages(dump: &str) -> Vec<(String, String)> {
    PACKAGES
        .iter()
        .map(|package| {
            let run = hype(&repository(), &["check", "--dump", dump, package]);
            assert_eq!(run.end, End::Status(0), "{package}: {}", run.stderr);
            ((*package).to_owned(), run.stdout)
        })
        .collect()
}

#[test]
#[ignore = "runs SPIR-V's validator, which CI has on Linux"]
fn each_shader_is_valid() {
    if OS != "linux" {
        return;
    }
    let of_packages = ["spirv", "spirv-test"].map(of_packages);
    for (of, text) in expected("spirv")
        .into_iter()
        .chain(of_packages.into_iter().flatten())
    {
        assert!(hold(&of, &text) > 0, "{of}");
    }
}

/// The system compiles the text of each shader and makes a pipeline of it, as the library has it do. Xcode has the same
/// compiler as a program only where it was fetched.
#[test]
#[ignore = "compiles shaders by Metal, which CI has on a Mac"]
fn metal_takes_each_shader() {
    if OS != "macos" {
        return;
    }
    let mut files = Vec::new();
    let of_packages = ["metal", "metal-test"].map(of_packages);
    for (of, text) in expected("metal")
        .into_iter()
        .chain(of_packages.into_iter().flatten())
    {
        // Each starts with a line for its path.
        for shader in text.split(START).skip(1) {
            let name = of.rsplit('/').next().unwrap();
            files.push((
                format!("{name}_{}.metal", files.len()),
                format!("{START}{shader}").into_bytes(),
            ));
        }
    }
    assert!(!files.is_empty());
    let program = "compile.swift";
    let mut listed: Vec<(&str, &[u8])> = vec![(program, include_bytes!("compile.swift"))];
    listed.extend(
        files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice())),
    );
    let folder = SCRATCH.folder("metal", &listed);
    let mut command = Command::new("swift");
    command.args(listed.iter().map(|(name, _)| name));
    let run = output_of(command.current_dir(&folder), b"");
    let said = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.end, End::Status(0), "{said}");
}
