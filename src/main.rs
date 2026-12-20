// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! CLI for the SigmaOS `cut` port — faithful to GNU coreutils cut:
//! getopt_long emulation, FATAL_ERROR diagnostics, per-file processing.

use sigmaos_cut::{cut_bytes, cut_fields, set_fields, Cur};
use std::env;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::process::ExitCode;

const VERSION: &str = "cut (GNU coreutils) 9.4\n\
Copyright (C) 2023 Free Software Foundation, Inc.\n\
License GPLv3+: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.\n\
This is free software: you are free to change and redistribute it.\n\
There is NO WARRANTY, to the extent permitted by law.\n\
\n\
Written by David M. Ihnat, David MacKenzie, and Jim Meyering.\n";

fn prog() -> String {
    env::args_os()
        .next()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cut".into())
}

fn usage_full() -> String {
    let p = prog();
    format!(
        r#"Usage: {p} OPTION... [FILE]...
Print selected parts of lines from each FILE to standard output.

With no FILE, or when FILE is -, read standard input.

Mandatory arguments to long options are mandatory for short options too.
  -b, --bytes=LIST        select only these bytes
  -c, --characters=LIST   select only these characters
  -d, --delimiter=DELIM   use DELIM instead of TAB for field delimiter
  -f, --fields=LIST       select only these fields;  also print any line
                            that contains no delimiter character, unless
                            the -s option is specified
  -n                      (ignored)
      --complement        complement the set of selected bytes, characters
                            or fields
  -s, --only-delimited    do not print lines not containing delimiters
      --output-delimiter=STRING  use STRING as the output delimiter
                            the default is to use the input delimiter
  -z, --zero-terminated   line delimiter is NUL, not newline
      --help        display this help and exit
      --version     output version information and exit

Use one, and only one of -b, -c or -f.  Each LIST is made up of one
range, or many ranges separated by commas.  Selected input is written
in the same order that it is read, and is written exactly once.
Each range is one of:

  N     N'th byte, character or field, counted from 1
  N-    from N'th byte, character or field, to end of line
  N-M   from N'th to M'th (included) byte, character or field
  -M    from first to M'th (included) byte, character or field

GNU coreutils online help: <https://www.gnu.org/software/coreutils/>
Full documentation <https://www.gnu.org/software/coreutils/cut>
or available locally via: info '(coreutils) cut invocation'
"#
    )
}

fn try_help() -> ! {
    eprintln!("Try '{} --help' for more information.", prog());
    std::process::exit(1);
}

fn fatal(msg: &str) -> ! {
    eprintln!("{}: {}", prog(), msg);
    try_help();
}

// ---- getopt_long emulation -------------------------------------------

struct LongOpt {
    name: &'static str,
    has_arg: bool, // required_argument
    val: char,     // short char or private-use pseudo code
}

const LONGOPTS: &[LongOpt] = &[
    LongOpt {
        name: "bytes",
        has_arg: true,
        val: 'b',
    },
    LongOpt {
        name: "characters",
        has_arg: true,
        val: 'c',
    },
    LongOpt {
        name: "fields",
        has_arg: true,
        val: 'f',
    },
    LongOpt {
        name: "delimiter",
        has_arg: true,
        val: 'd',
    },
    LongOpt {
        name: "only-delimited",
        has_arg: false,
        val: 's',
    },
    LongOpt {
        name: "output-delimiter",
        has_arg: true,
        val: '\u{e000}',
    },
    LongOpt {
        name: "complement",
        has_arg: false,
        val: '\u{e001}',
    },
    LongOpt {
        name: "zero-terminated",
        has_arg: false,
        val: 'z',
    },
    LongOpt {
        name: "help",
        has_arg: false,
        val: '\u{e002}',
    },
    LongOpt {
        name: "version",
        has_arg: false,
        val: '\u{e003}',
    },
];

fn short_takes_arg(c: char) -> bool {
    matches!(c, 'b' | 'c' | 'd' | 'f')
}

struct Opts {
    spec_list: Option<String>,
    byte_mode: bool,
    delim_specified: bool,
    delim: u8,
    suppress: bool,
    complement: bool,
    zero: bool,
    out_delim: Option<Vec<u8>>, // explicit --output-delimiter bytes
    files: Vec<OsString>,
    help: bool,
    version: bool,
}

fn getopt_error(msg: String) -> ! {
    eprintln!("{}: {}", prog(), msg);
    try_help();
}

/// Resolve a (possibly abbreviated) long option name.
fn resolve_long(name: &str, disp: &str) -> Result<&'static LongOpt, String> {
    let matches: Vec<&LongOpt> = LONGOPTS
        .iter()
        .filter(|o| o.name.starts_with(name))
        .collect();
    match matches.len() {
        0 => Err(format!("unrecognized option '--{}'", name)),
        1 => Ok(matches[0]),
        _ => {
            let poss: Vec<String> = matches.iter().map(|o| format!("'--{}'", o.name)).collect();
            Err(format!(
                "option '--{}' is ambiguous; possibilities: {}",
                disp,
                poss.join(" ")
            ))
        }
    }
}

fn parse_args(args: &[OsString]) -> Opts {
    let mut o = Opts {
        spec_list: None,
        byte_mode: false,
        delim_specified: false,
        delim: 0,
        suppress: false,
        complement: false,
        zero: false,
        out_delim: None,
        files: Vec::new(),
        help: false,
        version: false,
    };

    let argstr = |i: usize| -> String { args[i].to_string_lossy().into_owned() };

    let mut i = 1usize;
    let mut end_opts = false;
    while i < args.len() {
        let a = argstr(i);
        if end_opts || !a.starts_with('-') || a == "-" {
            o.files.push(args[i].clone());
            i += 1;
            continue;
        }
        if a == "--" {
            end_opts = true;
            i += 1;
            continue;
        }
        if let Some(long) = a.strip_prefix("--") {
            // split name=value
            let (name, inline_val) = match long.find('=') {
                Some(p) => (&long[..p], Some(long[p + 1..].to_string())),
                None => (long, None),
            };
            // unrecognized-option diagnostic keeps the =val suffix
            let display = match &inline_val {
                Some(v) => format!("{}={}", name, v),
                None => name.to_string(),
            };
            let opt = match resolve_long(name, &display) {
                Ok(op) => op,
                Err(mut e) => {
                    if e.starts_with("unrecognized option") {
                        e = format!("unrecognized option '--{}'", display);
                    }
                    getopt_error(e);
                }
            };
            let mut val: Option<String> = inline_val;
            if opt.has_arg && val.is_none() {
                if i + 1 < args.len() {
                    val = Some(argstr(i + 1));
                    i += 1;
                } else {
                    getopt_error(format!("option '--{}' requires an argument", opt.name));
                }
            }
            if !opt.has_arg && val.is_some() {
                getopt_error(format!("option '--{}' doesn't allow an argument", opt.name));
            }
            apply(&mut o, opt.val, val.as_deref());
            i += 1;
            continue;
        }
        // short option cluster: a[1..]
        let bytes = a.as_bytes();
        let mut j = 1usize;
        while j < bytes.len() {
            let c = bytes[j] as char;
            if !short_takes_arg(c) && !matches!(c, 'n' | 's' | 'z') {
                getopt_error(format!("invalid option -- '{}'", c));
            }
            if short_takes_arg(c) {
                // rest of this arg is the value, else next argv
                let v = if j + 1 < bytes.len() {
                    a[j + 1..].to_string()
                } else if i + 1 < args.len() {
                    i += 1;
                    argstr(i)
                } else {
                    getopt_error(format!("option requires an argument -- '{}'", c));
                };
                apply(&mut o, c, Some(&v));
                break; // consumed rest of cluster
            }
            apply(&mut o, c, None);
            j += 1;
        }
        i += 1;
    }
    o
}

fn apply(o: &mut Opts, val: char, arg: Option<&str>) {
    match val {
        'b' | 'c' => {
            o.byte_mode = true;
            if o.spec_list.is_some() {
                fatal("only one list may be specified");
            }
            o.spec_list = Some(arg.unwrap_or("").to_string());
        }
        'f' => {
            if o.spec_list.is_some() {
                fatal("only one list may be specified");
            }
            o.spec_list = Some(arg.unwrap_or("").to_string());
        }
        'd' => {
            let a = arg.unwrap_or("");
            let ab = a.as_bytes();
            if ab.len() > 1 {
                fatal("the delimiter must be a single character");
            }
            o.delim = if ab.is_empty() { 0 } else { ab[0] };
            o.delim_specified = true;
        }
        '\u{e000}' => {
            // --output-delimiter: '' means a single NUL byte
            let a = arg.unwrap_or("");
            o.out_delim = Some(if a.is_empty() {
                vec![0u8]
            } else {
                a.as_bytes().to_vec()
            });
        }
        '\u{e001}' => o.complement = true,
        'n' => {}
        's' => o.suppress = true,
        'z' => o.zero = true,
        '\u{e002}' => o.help = true,
        '\u{e003}' => o.version = true,
        _ => unreachable!(),
    }
}

// ---- cut_file equivalent ----------------------------------------------

struct FileResult {
    ok: bool,
    read_err: Option<(String, String)>, // (display name, os message)
}

#[allow(clippy::too_many_arguments)]
fn cut_stream<R: io::BufRead>(
    cur: &mut Cur<R>,
    out: &mut dyn Write,
    frp: &[sigmaos_cut::Range],
    byte_mode: bool,
    delim: u8,
    line_delim: u8,
    suppress: bool,
    out_delim: &[u8],
    out_delim_explicit: bool,
) -> Result<(), io::Error> {
    if byte_mode {
        let d = if out_delim_explicit {
            Some(out_delim)
        } else {
            None
        };
        cut_bytes(cur, out, frp.to_vec(), line_delim, d)
    } else {
        cut_fields(
            cur,
            out,
            frp.to_vec(),
            delim,
            line_delim,
            suppress,
            out_delim,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn cut_one(
    name: &std::ffi::OsStr,
    is_stdin: bool,
    out: &mut dyn Write,
    frp: &[sigmaos_cut::Range],
    byte_mode: bool,
    delim: u8,
    line_delim: u8,
    suppress: bool,
    out_delim: &[u8],
    out_delim_explicit: bool,
) -> FileResult {
    if is_stdin {
        let stdin = io::stdin();
        let lock = stdin.lock();
        let mut cur = Cur::new(BufReader::new(lock));
        let r = cut_stream(
            &mut cur,
            out,
            frp,
            byte_mode,
            delim,
            line_delim,
            suppress,
            out_delim,
            out_delim_explicit,
        );
        return finish(name, cur.error, r);
    }
    match File::open(name) {
        Ok(f) => {
            let mut cur = Cur::new(BufReader::new(f));
            let r = cut_stream(
                &mut cur,
                out,
                frp,
                byte_mode,
                delim,
                line_delim,
                suppress,
                out_delim,
                out_delim_explicit,
            );
            finish(name, cur.error, r)
        }
        Err(e) => FileResult {
            ok: false,
            read_err: Some((name.to_string_lossy().into_owned(), os_msg(&e))),
        },
    }
}

fn finish(
    name: &std::ffi::OsStr,
    read_err: Option<io::Error>,
    write_res: Result<(), io::Error>,
) -> FileResult {
    // write_error() fires immediately on stdout failure
    if let Err(e) = write_res {
        if e.kind() == io::ErrorKind::BrokenPipe {
            // SIGPIPE death in C; terminate quietly
            std::process::exit(1);
        }
        eprintln!("{}: write error", prog());
        std::process::exit(1);
    }
    match read_err {
        Some(e) => FileResult {
            ok: false,
            read_err: Some((name.to_string_lossy().into_owned(), os_msg(&e))),
        },
        None => FileResult {
            ok: true,
            read_err: None,
        },
    }
}

fn os_msg(e: &io::Error) -> String {
    let msg = e.to_string();
    msg.split(" (os error").next().unwrap_or(&msg).to_string()
}

/// Whether the resolved LC_MESSAGES locale name starts with "en_", which
/// suppresses the translation-bugs line in GNU --help output
/// (coreutils emit_ancillary_info). LC_ALL > LC_MESSAGES > LANG; an
/// "en_*" locale that is not installed resolves to "C" instead.
fn lc_messages_is_en() -> bool {
    let candidate = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(std::env::var_os)
        .find(|v| !v.is_empty())
        .map(|v| v.to_string_lossy().into_owned())
        .unwrap_or_else(|| "C".to_string());
    candidate.starts_with("en_") && locale_installed(&candidate)
}

fn locale_installed(name: &str) -> bool {
    use std::sync::OnceLock;
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    let list = LIST.get_or_init(|| {
        std::process::Command::new("locale")
            .arg("-a")
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    });
    let want = split_locale(name);
    list.iter()
        .map(|e| split_locale(e.trim()))
        .any(|(l, c)| l == want.0 && c == want.1)
}

fn split_locale(name: &str) -> (String, String) {
    match name.split_once('.') {
        Some((l, c)) => (l.to_string(), normalize_codeset(c)),
        None => (name.to_string(), String::new()),
    }
}

fn normalize_codeset(codeset: &str) -> String {
    codeset
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Insert the translation-bugs line after the online-help footer when
/// the locale calls for it, mirroring coreutils emit_ancillary_info().
fn with_translation_line(help: &str) -> String {
    if lc_messages_is_en() {
        return help.to_string();
    }
    const ANCHOR: &str = "GNU coreutils online help: <https://www.gnu.org/software/coreutils/>\n";
    help.replacen(
        ANCHOR,
        &format!("{ANCHOR}Report any translation bugs to <https://translationproject.org/team/>\n"),
        1,
    )
}

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().collect();
    let o = parse_args(&args);

    if o.help {
        print!("{}", with_translation_line(&usage_full()));
        return ExitCode::SUCCESS;
    }
    if o.version {
        print!("{}", VERSION);
        return ExitCode::SUCCESS;
    }

    let spec = match &o.spec_list {
        Some(s) => s.clone(),
        None => fatal("you must specify a list of bytes, characters, or fields"),
    };

    if o.byte_mode {
        if o.delim_specified {
            fatal("an input delimiter may be specified only when operating on fields");
        }
        if o.suppress {
            fatal("suppressing non-delimited lines makes sense\n\tonly when operating on fields");
        }
    }

    let frp = match set_fields(&spec, o.byte_mode, o.complement) {
        Ok(f) => f,
        Err(m) => fatal(&m),
    };

    let delim = if o.delim_specified { o.delim } else { b'\t' };
    let line_delim = if o.zero { 0 } else { b'\n' };
    let out_delim: Vec<u8> = match &o.out_delim {
        Some(d) => d.clone(),
        None => vec![delim],
    };
    let out_delim_explicit = o.out_delim.is_some();

    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    let mut ok = true;
    if o.files.is_empty() {
        let r = cut_one(
            std::ffi::OsStr::new("-"),
            true,
            &mut out,
            &frp,
            o.byte_mode,
            delim,
            line_delim,
            o.suppress,
            &out_delim,
            out_delim_explicit,
        );
        if !r.ok {
            ok = false;
            if let Some((n, m)) = r.read_err {
                eprintln!("{}: {}: {}", prog(), lquote_name(&n), m);
            }
        }
    } else {
        for f in &o.files {
            let is_stdin = f == std::ffi::OsStr::new("-");
            let r = cut_one(
                f,
                is_stdin,
                &mut out,
                &frp,
                o.byte_mode,
                delim,
                line_delim,
                o.suppress,
                &out_delim,
                out_delim_explicit,
            );
            if !r.ok {
                ok = false;
                if let Some((n, m)) = r.read_err {
                    eprintln!("{}: {}: {}", prog(), lquote_name(&n), m);
                }
            }
        }
    }

    let _ = out.flush();
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// quotef(): locale-aware quoting for file names in diagnostics.
fn lquote_name(s: &str) -> String {
    sigmaos_cut::quotef(s)
}
