// Copyright 2020 The Evcxr Authors.
//
// Licensed under the Apache License, Version 2.0 <LICENSE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license <LICENSE
// or https://opensource.org/licenses/MIT>, at your option. This file may not be
// copied, modified, or distributed except according to those terms.

use std::io::Write;
use std::path::Path;
use std::process;

// Checks that our binary can be executed. This used to be an important thing to
// check due to https://github.com/rust-lang/rust/issues/45601 which meant that
// we could easily end up with a binary that couldn't be executed (without
// LD_LIBRARY PATH or similar). That bug is now long fixed, but this test
// perhaps still has some value.
#[test]
fn test_binary_execution() {
    let output = process::Command::new(env!("CARGO_BIN_EXE_evcxr"))
        .env_remove("LD_LIBRARY_PATH")
        .output()
        .unwrap();
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    let stderr = std::str::from_utf8(&output.stderr).unwrap();
    assert_eq!(stderr, "");
    if !stdout.contains("Welcome to evcxr") {
        panic!("Unexpected output:\n{stdout:?}");
    }
}

fn run_evcxr(dir: &Path, args: &[&str], input: &str) -> process::Output {
    let mut child = process::Command::new(env!("CARGO_BIN_EXE_evcxr"))
        .args(args)
        .arg("--disable-readline")
        .current_dir(dir)
        // Don't pick up the configuration of whoever is running the tests.
        .env("EVCXR_CONFIG_DIR", dir.join("config"))
        .stdin(process::Stdio::piped())
        .stdout(process::Stdio::piped())
        .stderr(process::Stdio::piped())
        .spawn()
        .unwrap();
    // This fails if evcxr has already exited, which is what we expect when an argument is bad.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn create_crate(dir: &Path, name: &str, file: &str, code: &str) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
    )
    .unwrap();
    std::fs::write(dir.join("src").join(file), code).unwrap();
}

#[track_caller]
fn assert_prints(output: &process::Output, expected: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains(expected),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
}

#[track_caller]
fn assert_fails_to_start(output: &process::Output, expected: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && !stdout.contains(">> ") && stderr.contains(expected),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
}

#[test]
fn local_crates() {
    let tempdir = tempfile::tempdir().unwrap();
    let root = tempdir.path();
    create_crate(
        &root.join("first"),
        "first",
        "lib.rs",
        "pub fn name() -> String { \"I am first\".to_uppercase() }",
    );
    create_crate(
        &root.join("the second"),
        "second-crate",
        "lib.rs",
        "pub fn name() -> String { \"I am second\".to_uppercase() }",
    );
    create_crate(&root.join("app"), "app", "main.rs", "fn main() {}");
    create_crate(
        &root.join("broken"),
        "broken",
        "lib.rs",
        "pub fn f() -> i32 { \"\" }",
    );
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"first\", \"the second\", \"app\", \"broken\"]\n",
    )
    .unwrap();

    let output = run_evcxr(&root.join("first"), &["--local"], "first::name()\n");
    assert_prints(&output, "I AM FIRST");
    let output = run_evcxr(root, &["-p", "second-crate"], "second_crate::name()\n");
    assert_prints(&output, "I AM SECOND");
    let output = run_evcxr(
        &root.join("first"),
        &[],
        ":local_dep\n:local_dep second-crate\nfirst::name() + &second_crate::name()\n",
    );
    assert_prints(&output, "I AM FIRSTI AM SECOND");

    let output = run_evcxr(root, &["--local"], "1\n");
    assert_fails_to_start(&output, "virtual workspace");
    let output = run_evcxr(root, &["--package", "third"], "1\n");
    assert_fails_to_start(&output, "`third` not found");
    let output = run_evcxr(&root.join("first"), &["--package", ""], "1\n");
    assert_fails_to_start(&output, "a value is required");
    let output = run_evcxr(root, &["--package", "app"], "1\n");
    assert_fails_to_start(&output, "missing a lib target");
    let output = run_evcxr(root, &["--package", "broken"], "1\n");
    assert_fails_to_start(&output, "mismatched types");
    assert_fails_to_start(&output, "lib.rs:1:");
}

#[test]
fn local_without_crate() {
    let tempdir = tempfile::tempdir().unwrap();
    let output = run_evcxr(tempdir.path(), &["--local"], "1\n");
    assert_fails_to_start(&output, "could not find `Cargo.toml`");
}
