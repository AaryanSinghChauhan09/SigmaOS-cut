// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for the SigmaOS `cut` port (AAA pattern).
//!
//! Unit-level coverage of `set_fields`/`cut_bytes`/`cut_fields`/`quotef`,
//! plus binary-level tests that diff `sigmaos-cut` against the system
//! GNU `cut` byte-for-byte.

use sigmaos_cut::{cut_bytes, cut_fields, quotef, set_fields, Cur, Range, UINTMAX_MAX};
use std::io::{BufReader, Cursor, Write};
use std::process::{Command, Output, Stdio};

fn ranges(spec: &str) -> Vec<Range> {
    set_fields(spec, true, false).unwrap()
}

fn run_bytes(input: &[u8], spec: &str, delim: Option<u8>) -> Vec<u8> {
    let frp = ranges(spec);
    let mut cur = Cur::new(BufReader::new(Cursor::new(input.to_vec())));
    let mut out = Vec::new();
    match delim {
        Some(d) => cut_fields(&mut cur, &mut out, frp, d, b'\n', false, &[d]).unwrap(),
        None => cut_bytes(&mut cur, &mut out, frp, b'\n', None).unwrap(),
    }
    out
}

// ---------------------------------------------------------------------------
// set_fields — range-list parsing (gnulib set-fields semantics)
// ---------------------------------------------------------------------------

#[test]
fn set_fields_single_and_ranges() {
    // Arrange & Act & Assert
    assert_eq!(
        ranges("3"),
        vec![
            Range { lo: 3, hi: 3 },
            Range {
                lo: UINTMAX_MAX,
                hi: UINTMAX_MAX
            }
        ]
    );
    assert_eq!(
        ranges("1-3,5"),
        vec![
            Range { lo: 1, hi: 3 },
            Range { lo: 5, hi: 5 },
            Range {
                lo: UINTMAX_MAX,
                hi: UINTMAX_MAX
            },
        ]
    );
    assert_eq!(
        ranges("-2"),
        vec![
            Range { lo: 1, hi: 2 },
            Range {
                lo: UINTMAX_MAX,
                hi: UINTMAX_MAX
            }
        ]
    );
    assert_eq!(
        ranges("4-"),
        vec![
            Range {
                lo: 4,
                hi: UINTMAX_MAX
            },
            Range {
                lo: UINTMAX_MAX,
                hi: UINTMAX_MAX
            }
        ]
    );
}

#[test]
fn set_fields_merges_overlapping_and_sorts() {
    // Arrange & Act
    let r = ranges("5-7,1-3,2-4,9");
    // Assert: sorted, overlapping merged, sentinel last
    assert_eq!(
        r,
        vec![
            Range { lo: 1, hi: 4 },
            Range { lo: 5, hi: 7 },
            Range { lo: 9, hi: 9 },
            Range {
                lo: UINTMAX_MAX,
                hi: UINTMAX_MAX
            },
        ]
    );
}

#[test]
fn set_fields_accepts_blanks_as_separators() {
    // Arrange & Act & Assert: spaces/tabs separate ranges like commas
    assert_eq!(
        ranges("1 3\t5-6"),
        vec![
            Range { lo: 1, hi: 1 },
            Range { lo: 3, hi: 3 },
            Range { lo: 5, hi: 6 },
            Range {
                lo: UINTMAX_MAX,
                hi: UINTMAX_MAX
            },
        ]
    );
}

#[test]
fn set_fields_rejects_bad_specs() {
    // Arrange & Act & Assert
    for (spec, msg) in [
        ("", "numbered from 1"),
        ("0", "byte/character positions are numbered from 1"),
        ("-", "invalid range with no endpoint: -"),
        ("5-3", "invalid decreasing range"),
        ("1--3", "invalid byte or character range"),
        ("1,,2", "numbered from 1"),
    ] {
        let err = set_fields(spec, true, false).unwrap_err();
        assert!(
            err.contains(msg),
            "spec {spec:?}: got {err:?}, want {msg:?}"
        );
    }
}

#[test]
fn set_fields_field_mode_diagnostics_differ() {
    // Arrange & Act & Assert: -f reports "field", -b reports "byte/character"
    assert!(set_fields("0", false, false)
        .unwrap_err()
        .contains("fields are numbered from 1"));
    assert!(set_fields("x", false, false)
        .unwrap_err()
        .contains("invalid field value"));
}

#[test]
fn set_fields_rejects_overflow() {
    // Arrange & Act & Assert
    let err = set_fields("99999999999999999999999999", true, false).unwrap_err();
    assert!(err.contains("is too large"), "got: {err}");
}

#[test]
fn set_fields_complement_inverts() {
    // Arrange & Act
    let r = set_fields("2-3", true, true).unwrap();
    // Assert: complement of {2,3} over positions ≥1 is {1} ∪ {4..MAX}
    assert_eq!(
        r,
        vec![
            Range { lo: 1, hi: 1 },
            Range {
                lo: 4,
                hi: UINTMAX_MAX
            },
            Range {
                lo: UINTMAX_MAX,
                hi: UINTMAX_MAX
            },
        ]
    );
}

// ---------------------------------------------------------------------------
// cut_bytes / cut_fields — selection engines
// ---------------------------------------------------------------------------

#[test]
fn cut_bytes_selects_positions_per_line() {
    // Arrange
    let input = b"abcdef\nghijkl\n";
    // Act
    let out = run_bytes(input, "1-2,5", None);
    // Assert
    assert_eq!(out, b"abe\nghk\n");
}

#[test]
fn cut_bytes_complement_and_open_ranges() {
    // Arrange & Act: complement of positions 2-4 is {1} ∪ {5..end}
    let frp = set_fields("2-4", true, true).unwrap();
    let mut cur = Cur::new(BufReader::new(Cursor::new(b"abcdef\n".to_vec())));
    let mut out = Vec::new();
    cut_bytes(&mut cur, &mut out, frp, b'\n', None).unwrap();
    // Assert: "abcdef" minus bcde = "af"… positions 5,6 (e,f) are kept
    assert_eq!(out, b"aef\n");
}

#[test]
fn cut_bytes_output_delimiter_between_ranges() {
    // Arrange: --output-delimiter only applies between disjoint ranges
    let mut cur = Cur::new(BufReader::new(Cursor::new(b"abcdef\n".to_vec())));
    let mut out = Vec::new();
    let frp = ranges("1-2,4-5");
    cut_bytes(&mut cur, &mut out, frp, b'\n', Some(b"::")).unwrap();
    // Assert
    assert_eq!(out, b"ab::de\n");
}

#[test]
fn cut_bytes_trailing_line_without_newline() {
    // Arrange & Act & Assert: C writes the delimiter on EOF-terminated line
    let out = run_bytes(b"abc", "2", None);
    assert_eq!(out, b"b\n");
}

#[test]
fn cut_fields_basic_and_delimiter() {
    // Arrange
    let input = b"a:b:c\n1:2:3\n";
    // Act
    let out = run_bytes(input, "1,3", Some(b':'));
    // Assert: default output delimiter is the input delimiter
    assert_eq!(out, b"a:c\n1:3\n");
}

#[test]
fn cut_fields_undelimited_lines_pass_through() {
    // Arrange: no -s → lines without the delimiter print whole
    let input = b"a:b\nnodelim\nx:y:z\n";
    // Act
    let out = run_bytes(input, "2", Some(b':'));
    // Assert
    assert_eq!(out, b"b\nnodelim\ny\n");
}

#[test]
fn cut_fields_suppress_undelimited() {
    // Arrange & Act
    let mut cur = Cur::new(BufReader::new(Cursor::new(b"a:b\nnodelim\n".to_vec())));
    let mut out = Vec::new();
    let frp = ranges("2");
    cut_fields(&mut cur, &mut out, frp, b':', b'\n', true, b":").unwrap();
    // Assert
    assert_eq!(out, b"b\n");
}

#[test]
fn cut_fields_custom_output_delimiter() {
    // Arrange & Act & Assert
    let mut cur = Cur::new(BufReader::new(Cursor::new(b"a:b:c\n".to_vec())));
    let mut out = Vec::new();
    let frp = ranges("1,3");
    cut_fields(&mut cur, &mut out, frp, b':', b'\n', false, b"|").unwrap();
    assert_eq!(out, b"a|c\n");
}

// ---------------------------------------------------------------------------
// quotef — shell-escape quoting for diagnostics
// ---------------------------------------------------------------------------

#[test]
fn quotef_plain_names_unquoted() {
    // Arrange & Act & Assert
    assert_eq!(quotef("file.txt"), "file.txt");
    assert_eq!(quotef("simple"), "simple");
}

#[test]
fn quotef_shell_metachars_get_quoted() {
    // Arrange & Act & Assert: space forces quoting
    let q = quotef("a b");
    assert!(q.contains('\''), "got: {q}");
    assert!(q.contains("a b"));
}

// ---------------------------------------------------------------------------
// Binary: differential vs GNU cut
// ---------------------------------------------------------------------------

fn sys_cut(args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new("cut")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

/// Path to a directory containing a `cut` symlink to our binary, so
/// argv[0] (and thus diagnostics' program name) is `cut` like GNU's.
fn cut_shim_dir() -> std::path::PathBuf {
    static SHIM: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    SHIM.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("sigmaos-cut-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("cut");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sigmaos-cut"), &link).unwrap();
        dir
    })
    .clone()
}

fn our_cut(args: &[&str], input: &[u8]) -> Output {
    let shim = cut_shim_dir();
    let path = format!("{}:/usr/bin:/bin", shim.display());
    let mut child = Command::new("cut")
        .args(args)
        .env("PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn assert_same(args: &[&str], input: &[u8]) {
    let gnu = sys_cut(args, input);
    let ours = our_cut(args, input);
    assert_eq!(
        ours.status.code(),
        gnu.status.code(),
        "exit code differs for {args:?}: ours={:?} gnu={:?}",
        ours.status.code(),
        gnu.status.code()
    );
    assert_eq!(
        ours.stdout,
        gnu.stdout,
        "stdout differs for {args:?}\ngnu: {:?}\nours: {:?}",
        String::from_utf8_lossy(&gnu.stdout),
        String::from_utf8_lossy(&ours.stdout)
    );
}

#[test]
fn binary_matches_gnu_across_option_matrix() {
    // Arrange
    let text = b"hello world\nfoo:bar:baz\na\tb\tc\nno-delimiter-here\nlast-no-newline";
    let cases: &[&[&str]] = &[
        &["-b", "1-3"],
        &["-b", "2,5-"],
        &["-b", "-4"],
        &["-c", "1,3,5"],
        &["-b", "2-4", "--complement"],
        &["-b", "1-2,4-5", "--output-delimiter=XX"],
        &["-f", "2", "-d", ":"],
        &["-f", "1,3", "-d", ":"],
        &["-f", "2-", "-d", ":"],
        &["-f", "2", "-d", ":", "-s"],
        &["-f", "1,3", "-d", ":", "--output-delimiter=|"],
        &["-f", "2"], // TAB delimiter
        &["--fields=2", "--delimiter=:", "--only-delimited"],
        &["-z", "-b", "1-2"],
        &["-n", "-b", "3"], // -n ignored
        &["--bytes=2-4"],
    ];
    for args in cases {
        // Act & Assert
        assert_same(args, text);
    }
}

#[test]
fn binary_matches_gnu_on_multiline_fields() {
    // Arrange
    let input = b"a:b:c:d\n1:2:3:4:5\n:::\nplain\nx:\n";
    // Act & Assert
    for args in [
        &["-f", "2", "-d", ":"][..],
        &["-f", "1-3", "-d", ":"][..],
        &["-f", "4-", "-d", ":", "-s"][..],
        &["-f", "2", "-d", ":", "--complement"][..],
    ] {
        assert_same(args, input);
    }
}

#[test]
fn binary_error_paths_match_gnu() {
    // Arrange & Act & Assert: diagnostics + exit codes
    for args in [
        &["-b", "0"][..],
        &["-f", "2-1"][..],
        &["-b", "1", "-f", "2"][..],  // two lists
        &["-d", "ab", "-f", "1"][..], // multi-char delimiter
        &["-b", "1", "-d", ":"][..],  // -d with -b
        &["-b", "1", "-s"][..],       // -s with -b
        &["-b"][..],                  // missing argument
        &["--bogus"][..],
        &["-x"][..],
    ] {
        let gnu = sys_cut(args, b"");
        let ours = our_cut(args, b"");
        assert_eq!(ours.status.code(), gnu.status.code(), "exit for {args:?}");
        assert_eq!(ours.stdout, gnu.stdout, "stdout for {args:?}");
        // stderr differs only in program name (cut vs sigmaos-cut path);
        // compare after normalizing the prog prefix
        let norm = |b: &[u8]| -> String {
            String::from_utf8_lossy(b)
                .lines()
                .map(|l| {
                    l.split_once(": ")
                        .map(|(_, rest)| rest.to_string())
                        .unwrap_or_else(|| l.to_string())
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(norm(&ours.stderr), norm(&gnu.stderr), "stderr for {args:?}");
    }
}

#[test]
fn binary_help_and_version() {
    // Arrange & Act
    let help = our_cut(&["--help"], b"");
    let ver = our_cut(&["--version"], b"");
    // Assert
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage:"));
    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("cut (GNU coreutils)"));
}
