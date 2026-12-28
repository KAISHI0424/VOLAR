//! T3479: scripts that tests write and start at once.
#![cfg(unix)]

use std::process::Command;
use volar_testdata::{test_id, workspace_root, write_program};

/// Threads that each write a script and start it, over and over: none finds its
/// script busy in a program that another thread is starting. Written with
/// `std::fs::write` some do in nearly every run of this test.
#[test]
fn a_script_runs_as_soon_as_it_is_written() {
    let dir = std::env::temp_dir().join(format!("volar-write-program-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::thread::scope(|threads| {
        for thread in 0..8 {
            let dir = &dir;
            threads.spawn(move || {
                for k in 0..40 {
                    // The same file again and again, as a test may; a name
                    // that a shell would split, and text that it would expand.
                    let file = dir.join(format!("it's $1 {thread}.sh"));
                    write_program(
                        &file,
                        &format!("#!/bin/sh\necho '$HOME' `echo {k}` \"$1\"\n"),
                    );
                    let out = Command::new(&file).arg("a b").output();
                    let out = out.unwrap_or_else(|e| panic!("{thread}, {k}: {e}"));
                    assert_eq!(out.stdout, format!("$HOME {k} a b\n").into_bytes());
                }
            });
        }
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

/// No test makes a file it wrote itself one to start.
#[test]
fn tests_write_their_scripts_with_it() {
    let mut read = 0;
    for krate in std::fs::read_dir(workspace_root().join("crates")).unwrap() {
        let Ok(tests) = std::fs::read_dir(krate.unwrap().path().join("tests")) else {
            continue;
        };
        for file in tests.map(|f| f.unwrap().path()) {
            if file.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&file).unwrap();
                let own = concat!("Permissions", "Ext");
                assert!(!text.contains(own), "{}: write_program", file.display());
                read += 1;
            }
        }
    }
    assert!(read > 200, "{read} files");
}
