// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! Faithful port of GNU coreutils `cut` (cut.c + set-fields.c).
//!
//! Byte/character mode (`-b`/`-c`) and field mode (`-f`) over
//! comma/blank-separated range lists, `--complement`, `-d`, `-s`,
//! `--output-delimiter`, `-z` (NUL line delimiter).

use std::io::{self, BufRead, Write};

pub const UINTMAX_MAX: u64 = u64::MAX;

/// One finite range pair; `hi == UINTMAX_MAX` marks open-ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub lo: u64,
    pub hi: u64,
}

/// Parse a LIST argument exactly like gnulib/coreutils `set_fields`.
/// `use_pos` selects the "byte/character position" diagnostics used
/// by `-b`/`-c`; `complement` applies `--complement`.
/// Returns the merged range list plus the mandatory {MAX,MAX} sentinel.
pub fn set_fields(spec: &str, use_pos: bool, complement: bool) -> Result<Vec<Range>, String> {
    let b = spec.as_bytes();
    let mut i = 0usize;
    let mut frp: Vec<Range> = Vec::new();

    let mut initial: u64 = 1;
    let mut value: u64 = 0;
    let mut lhs_specified = false;
    let mut rhs_specified = false;
    let mut dash_found = false;
    let mut in_digits = false;
    let mut num_start = 0usize;

    // SETFLD_ALLOW_DASH is never used by cut; a lone '-' is an error.
    loop {
        let ch = if i < b.len() { b[i] } else { 0 };
        if ch == b'-' {
            in_digits = false;
            if dash_found {
                return Err(if use_pos {
                    "invalid byte or character range".into()
                } else {
                    "invalid field range".into()
                });
            }
            dash_found = true;
            i += 1;
            if lhs_specified && value == 0 {
                return Err(if use_pos {
                    "byte/character positions are numbered from 1".into()
                } else {
                    "fields are numbered from 1".into()
                });
            }
            initial = if lhs_specified { value } else { 1 };
            value = 0;
        } else if ch == b',' || ch == b' ' || ch == b'\t' || ch == 0 {
            in_digits = false;
            if dash_found {
                dash_found = false;
                if !lhs_specified && !rhs_specified {
                    return Err("invalid range with no endpoint: -".into());
                }
                if !rhs_specified {
                    frp.push(Range {
                        lo: initial,
                        hi: UINTMAX_MAX,
                    });
                } else {
                    if value < initial {
                        return Err("invalid decreasing range".into());
                    }
                    frp.push(Range {
                        lo: initial,
                        hi: value,
                    });
                }
                value = 0;
            } else {
                if value == 0 {
                    return Err(if use_pos {
                        "byte/character positions are numbered from 1".into()
                    } else {
                        "fields are numbered from 1".into()
                    });
                }
                frp.push(Range {
                    lo: value,
                    hi: value,
                });
                value = 0;
            }
            if ch == 0 {
                break;
            }
            i += 1;
            lhs_specified = false;
            rhs_specified = false;
        } else if ch.is_ascii_digit() {
            if !in_digits {
                num_start = i;
            }
            in_digits = true;
            if dash_found {
                rhs_specified = true;
            } else {
                lhs_specified = true;
            }
            let d = (ch - b'0') as u64;
            // DECIMAL_DIGIT_ACCUMULATE + value == UINTMAX_MAX check
            let (nv, ov) = value.overflowing_mul(10);
            let (nv, ov2) = nv.overflowing_add(d);
            if ov || ov2 || nv == UINTMAX_MAX {
                let mut len = 0usize;
                while num_start + len < b.len() && b[num_start + len].is_ascii_digit() {
                    len += 1;
                }
                let bad = String::from_utf8_lossy(&b[num_start..num_start + len]).into_owned();
                return Err(if use_pos {
                    format!("byte/character offset {} is too large", lquote(&bad))
                } else {
                    format!("field number {} is too large", lquote(&bad))
                });
            }
            value = nv;
            i += 1;
        } else {
            let rest = String::from_utf8_lossy(&b[i..]).into_owned();
            return Err(if use_pos {
                format!("invalid byte/character position {}", lquote(&rest))
            } else {
                format!("invalid field value {}", lquote(&rest))
            });
        }
    }

    if frp.is_empty() {
        return Err(if use_pos {
            "missing list of byte/character positions".into()
        } else {
            "missing list of fields".into()
        });
    }

    // qsort by lo, then merge overlapping ranges (C's nested-loop merge).
    frp.sort_by_key(|r| r.lo);
    let mut i = 0usize;
    while i < frp.len() {
        let j = i + 1;
        while j < frp.len() {
            if frp[j].lo <= frp[i].hi {
                if frp[j].hi > frp[i].hi {
                    frp[i].hi = frp[j].hi;
                }
                frp.remove(j);
            } else {
                break;
            }
        }
        i += 1;
    }

    if complement {
        let c = std::mem::take(&mut frp);
        if c[0].lo > 1 {
            frp.push(Range {
                lo: 1,
                hi: c[0].lo - 1,
            });
        }
        for k in 1..c.len() {
            if c[k - 1].hi.wrapping_add(1) == c[k].lo {
                continue;
            }
            frp.push(Range {
                lo: c[k - 1].hi.wrapping_add(1),
                hi: c[k].lo - 1,
            });
        }
        if c[c.len() - 1].hi < UINTMAX_MAX {
            frp.push(Range {
                lo: c[c.len() - 1].hi.wrapping_add(1),
                hi: UINTMAX_MAX,
            });
        }
    }

    frp.push(Range {
        lo: UINTMAX_MAX,
        hi: UINTMAX_MAX,
    });
    Ok(frp)
}

/// Locale-aware quote like gnulib `quote()` under UTF-8 locales.
pub fn lquote(s: &str) -> String {
    lquote_impl(s)
}

fn is_utf8_locale() -> bool {
    static UTF8: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *UTF8.get_or_init(|| {
        std::process::Command::new("locale")
            .arg("charmap")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("UTF-8"))
            .unwrap_or(false)
    })
}

fn lquote_impl(s: &str) -> String {
    if is_utf8_locale() {
        format!("‘{}’", s)
    } else {
        format!("'{}'", s)
    }
}

// ------------------------------------------------------------------
// quotef(): gnulib quotearg shell_escape_quoting_style + ':' in
// quote_these_too (coreutils quotef = quotearg_n_style_colon).
// Faithful port of quotearg_buffer_restyled for that configuration.
// ------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum QStyle {
    /// resolved shell_always_quoting_style (shell_escape_always
    /// resolves to the same in quotearg_buffer_restyled)
    ShellAlways,
    /// c_quoting_style (single-quote restyle)
    CQuote,
}

struct QState {
    out: Vec<u8>,
    elide: bool,
    style: QStyle,
    /// per-character flag (C resets `escaping` each iteration)
    escaping: bool,
    pending_shell_escape_end: bool,
    encountered_single_quote: bool,
    all_compat: bool,
    unibyte: bool,
    quote_these_colon: bool,
}

impl QState {
    #[inline]
    fn store(&mut self, c: u8) {
        self.out.push(c);
    }

    /// START_ESC — may force a full re-quote (elide pass).
    fn start_esc(&mut self) -> Result<(), ()> {
        if self.elide {
            return Err(());
        }
        self.escaping = true;
        if self.style == QStyle::ShellAlways && !self.pending_shell_escape_end {
            self.store(b'\'');
            self.store(b'$');
            self.store(b'\'');
            self.pending_shell_escape_end = true;
        }
        self.store(b'\\');
        Ok(())
    }

    /// END_ESC — runs before every store_c.
    fn end_esc(&mut self) {
        if self.pending_shell_escape_end && !self.escaping {
            self.store(b'\'');
            self.store(b'\'');
            self.pending_shell_escape_end = false;
        }
    }
}

/// One pass of quotearg_buffer_restyled.
/// Err(()) == C `goto force_outer_quoting_style`.
fn quotearg_pass(arg: &[u8], elide: bool, style: QStyle, qtt_colon: bool) -> Result<Vec<u8>, ()> {
    let n = arg.len();
    let mut q = QState {
        out: Vec::new(),
        elide,
        style,
        escaping: false,
        pending_shell_escape_end: false,
        encountered_single_quote: false,
        all_compat: true,
        unibyte: !is_utf8_locale(),
        quote_these_colon: qtt_colon,
    };
    let quote_string: &[u8] = if style == QStyle::CQuote { b"\"" } else { b"'" };
    let backslash_escapes = true;

    // style-resolution switch
    match style {
        QStyle::CQuote => {
            if !elide {
                q.store(b'"');
            }
        }
        QStyle::ShellAlways => {
            if !elide {
                q.store(b'\'');
            }
        }
    }

    let mut i = 0usize;
    while i < n {
        q.escaping = false;
        let mut is_right_quote = false;
        if !quote_string.is_empty() && arg[i..].starts_with(quote_string) {
            if elide {
                return Err(());
            }
            is_right_quote = true;
        }

        let c = arg[i];
        let mut compat = false;
        // final byte stored at store_c; `esc` triggers START_ESC first
        let mut esc: Option<u8> = None;
        // when Some, the multibyte store loop handles output itself
        let mut mb: Option<(usize, bool)> = None;
        // extra bytes emitted mid-switch ('\'' idiom)
        let mut pre: Option<&'static [u8]> = None;

        match c {
            0 => {
                q.start_esc()?;
                if style != QStyle::ShellAlways && i + 1 < n && arg[i + 1].is_ascii_digit() {
                    q.store(b'0');
                    q.store(b'0');
                }
                // c = '0' → store_escape → store_c stores '0'
                // (escaping already true from start_esc; end_esc skips)
                q.end_esc();
                q.store(b'0');
                q.all_compat = false;
                i += 1;
                continue;
            }
            b'?' => {
                if style == QStyle::ShellAlways && elide {
                    return Err(());
                }
                // compat stays false
            }
            0x07 => esc = Some(b'a'),
            0x08 => esc = Some(b'b'),
            0x0c => esc = Some(b'f'),
            b'\n' => {
                if style == QStyle::ShellAlways && elide {
                    return Err(());
                }
                esc = Some(b'n');
            }
            b'\r' => {
                if style == QStyle::ShellAlways && elide {
                    return Err(());
                }
                esc = Some(b'r');
            }
            b'\t' => {
                if style == QStyle::ShellAlways && elide {
                    return Err(());
                }
                esc = Some(b't');
            }
            0x0b => esc = Some(b'v'),
            b'\\' => {
                if style == QStyle::ShellAlways {
                    if elide {
                        return Err(());
                    }
                    // goto store_c directly: raw backslash, no START_ESC
                } else {
                    esc = Some(b'\\');
                }
            }
            b'{' | b'}' => {
                if n == 1 {
                    // isolated → #/~ group → i==0 → space/special group
                    compat = true;
                    if style == QStyle::ShellAlways && elide {
                        return Err(());
                    }
                }
                // n > 1 → break: compat stays false, stored raw
            }
            b'#' | b'~' => {
                if i == 0 {
                    compat = true;
                    if style == QStyle::ShellAlways && elide {
                        return Err(());
                    }
                }
                // i != 0 → break: compat stays false
            }
            b' ' => {
                compat = true;
                if style == QStyle::ShellAlways && elide {
                    return Err(());
                }
            }
            b'!' | b'"' | b'$' | b'&' | b'(' | b')' | b'*' | b';' | b'<' | b'=' | b'>' | b'['
            | b'^' | b'`' | b'|' => {
                if style == QStyle::ShellAlways && elide {
                    return Err(());
                }
            }
            b'\'' => {
                q.encountered_single_quote = true;
                compat = true;
                if style == QStyle::ShellAlways {
                    if elide {
                        return Err(());
                    }
                    pre = Some(b"'\\'");
                    q.pending_shell_escape_end = false;
                }
            }
            b'%'
            | b'+'
            | b','
            | b'-'
            | b'.'
            | b'/'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b']'
            | b'_'
            | b'a'..=b'z'
            | b':' => {
                compat = true;
            }
            _ => {
                mb = Some(scan_mb(arg, i, q.unibyte));
            }
        }

        if let Some((m, printable)) = mb {
            compat = printable;
            if 1 < m || (backslash_escapes && !printable) {
                let ilim = i + m;
                let mut j = i;
                let mut cc = arg[j];
                loop {
                    if backslash_escapes && !printable {
                        q.start_esc()?;
                        q.store(b'0' + (cc >> 6));
                        q.store(b'0' + ((cc >> 3) & 7));
                        cc = b'0' + (cc & 7);
                    } else if is_right_quote {
                        q.store(b'\\');
                        is_right_quote = false;
                    }
                    if ilim <= j + 1 {
                        break;
                    }
                    q.end_esc();
                    q.store(cc);
                    j += 1;
                    cc = arg[j];
                }
                // store_c for last byte
                q.end_esc();
                q.store(cc);
                if !compat {
                    q.all_compat = false;
                }
                i = j + 1;
                continue;
            }
            // single printable byte fell through to normal store_c
        }

        // quote_these_too check → store_escape path for ':'
        if !is_right_quote {
            let cond = (backslash_escapes && style != QStyle::ShellAlways) || elide;
            if cond && q.quote_these_colon && c == b':' {
                q.start_esc()?;
                q.end_esc();
                q.store(b':');
                if !compat {
                    q.all_compat = false;
                }
                i += 1;
                continue;
            }
        }

        if let Some(p) = pre {
            for &b in p {
                q.store(b);
            }
        }
        if esc.is_some() {
            q.start_esc()?;
        }
        q.end_esc();
        q.store(esc.unwrap_or(c));
        if !compat {
            q.all_compat = false;
        }
        i += 1;
    }

    if q.out.is_empty() && style == QStyle::ShellAlways && elide {
        return Err(());
    }

    // single-quote restyle → c_quoting_style
    if style == QStyle::ShellAlways && !elide && q.encountered_single_quote && q.all_compat {
        return quotearg_pass(arg, false, QStyle::CQuote, false);
    }

    // closing quote
    let qs: &[u8] = if style == QStyle::CQuote { b"\"" } else { b"'" };
    if !elide {
        for &b in qs {
            q.store(b);
        }
    }
    Ok(q.out)
}

/// scan one char / multibyte sequence: (length, printable)
fn scan_mb(arg: &[u8], i: usize, unibyte: bool) -> (usize, bool) {
    if unibyte {
        let c = arg[i];
        return (1, (0x20..=0x7e).contains(&c));
    }
    let rest = &arg[i..];
    match std::str::from_utf8(rest) {
        Ok(s) => {
            let ch = s.chars().next().unwrap();
            (ch.len_utf8(), is_c32print(ch))
        }
        Err(e) => {
            let v = e.valid_up_to();
            if v > 0 {
                let ch = std::str::from_utf8(&rest[..v])
                    .unwrap()
                    .chars()
                    .next()
                    .unwrap();
                (ch.len_utf8(), is_c32print(ch))
            } else {
                (1, false)
            }
        }
    }
}

/// Approximation of gnulib c32isprint.
fn is_c32print(ch: char) -> bool {
    !ch.is_control()
}

/// quotef(): shell-escape quoting, quoting only when needed.
/// Used for file-name diagnostics (coreutils quotef).
pub fn quotef(name: &str) -> String {
    let bytes = name.as_bytes();
    match quotearg_pass(bytes, true, QStyle::ShellAlways, true) {
        Ok(v) => String::from_utf8_lossy(&v).into_owned(),
        Err(()) => match quotearg_pass(bytes, false, QStyle::ShellAlways, false) {
            Ok(v) => String::from_utf8_lossy(&v).into_owned(),
            Err(()) => unreachable!(),
        },
    }
}

/// Minimal getc/ungetc reader over a `BufRead`.
pub struct Cur<R: BufRead> {
    r: R,
    pushback: Vec<u8>,
    pub error: Option<io::Error>,
    failed: bool,
}

impl<R: BufRead> Cur<R> {
    pub fn new(r: R) -> Self {
        Self {
            r,
            pushback: Vec::new(),
            error: None,
            failed: false,
        }
    }

    /// getc: Some(byte) or None on EOF/error (error latched like ferror).
    pub fn getc(&mut self) -> Option<u8> {
        if self.failed {
            return None;
        }
        if let Some(c) = self.pushback.pop() {
            return Some(c);
        }
        let mut b = [0u8; 1];
        loop {
            match self.r.read(&mut b) {
                Ok(0) => return None,
                Ok(_) => return Some(b[0]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.failed = true;
                    if self.error.is_none() {
                        self.error = Some(e);
                    }
                    return None;
                }
            }
        }
    }

    pub fn ungetc(&mut self, c: u8) {
        self.pushback.push(c);
    }

    /// getndelim2(delim, line_delim): read through the first byte equal
    /// to either delimiter (inclusive) or EOF. `None` corresponds to
    /// the C -1 return (EOF/error before any byte, or read error).
    pub fn read_until2(&mut self, d1: u8, d2: u8) -> Option<Vec<u8>> {
        let mut v = Vec::new();
        loop {
            match self.getc() {
                Some(c) => {
                    v.push(c);
                    if c == d1 || c == d2 {
                        return Some(v);
                    }
                }
                None => {
                    if self.failed {
                        // ferror → getndelim2 returns -1, buffer discarded
                        return None;
                    }
                    return if v.is_empty() { None } else { Some(v) };
                }
            }
        }
    }
}

/// Range cursor state shared by both modes (C's current_rp + frp).
struct Rp {
    frp: Vec<Range>,
    idx: usize,
}

impl Rp {
    fn new(frp: Vec<Range>) -> Self {
        Self { frp, idx: 0 }
    }
    fn reset(&mut self) {
        self.idx = 0;
    }
    #[inline]
    fn lo(&self) -> u64 {
        self.frp[self.idx].lo
    }
    #[inline]
    fn hi(&self) -> u64 {
        self.frp[self.idx].hi
    }
    /// next_item: bump index, advance range pair when past hi.
    #[inline]
    fn next_item(&mut self, item_idx: &mut u64) {
        *item_idx += 1;
        if *item_idx > self.hi() {
            self.idx += 1;
        }
    }
    /// print_kth
    #[inline]
    fn print_kth(&self, k: u64) -> bool {
        self.lo() <= k
    }
    /// is_range_start_index
    #[inline]
    fn is_range_start(&self, k: u64) -> bool {
        k == self.lo()
    }
}

/// cut_bytes: select bytes/characters. `out_delim` is Some(_) only
/// when --output-delimiter was given explicitly (C compares pointer
/// identity against the static default).
pub fn cut_bytes<R: BufRead, W: Write + ?Sized>(
    stream: &mut Cur<R>,
    out: &mut W,
    frp: Vec<Range>,
    line_delim: u8,
    out_delim: Option<&[u8]>,
) -> io::Result<()> {
    let mut rp = Rp::new(frp);
    let mut byte_idx: u64 = 0;
    let mut print_delimiter = false;

    loop {
        let c = stream.getc();
        match c {
            None => {
                if byte_idx > 0 {
                    out.write_all(&[line_delim])?;
                }
                break;
            }
            Some(c) if c == line_delim => {
                out.write_all(&[c])?;
                byte_idx = 0;
                print_delimiter = false;
                rp.reset();
            }
            Some(c) => {
                rp.next_item(&mut byte_idx);
                if rp.print_kth(byte_idx) {
                    if let Some(d) = out_delim {
                        if print_delimiter && rp.is_range_start(byte_idx) {
                            out.write_all(d)?;
                        }
                        print_delimiter = true;
                    }
                    out.write_all(&[c])?;
                }
            }
        }
    }
    Ok(())
}

/// cut_fields: select fields. Faithful port of the C state machine,
/// including the first-field buffering needed for `-s` semantics and
/// the `delim == line_delim` (i.e. `-d '\n'`) lookahead.
#[allow(clippy::too_many_arguments)]
pub fn cut_fields<R: BufRead, W: Write + ?Sized>(
    stream: &mut Cur<R>,
    out: &mut W,
    frp: Vec<Range>,
    delim: u8,
    line_delim: u8,
    suppress_non_delimited: bool,
    out_delim: &[u8],
) -> io::Result<()> {
    let mut rp = Rp::new(frp);
    let mut field_idx: u64 = 1;
    let mut found_any_selected_field = false;
    let mut c: i32 = 0; // C uses int c; EOF = -1

    // EOF probe: getc + ungetc — net effect is "return if stream empty".
    match stream.getc() {
        None => return Ok(()),
        Some(b) => stream.ungetc(b),
    }

    // buffer_first_field = suppress_non_delimited ^ !print_kth(1)
    let buffer_first_field = suppress_non_delimited != !rp.print_kth(1);

    loop {
        if field_idx == 1 && buffer_first_field {
            match stream.read_until2(delim, line_delim) {
                None => break, // len < 0 && (ferror || feof)
                Some(buf) => {
                    let field_1_buffer = buf;
                    let n_bytes = field_1_buffer.len();
                    debug_assert!(n_bytes != 0);
                    c = 0;

                    // First field extends to end of line (not delimited)?
                    if field_1_buffer[n_bytes - 1] != delim {
                        if !suppress_non_delimited {
                            out.write_all(&field_1_buffer)?;
                            if field_1_buffer[n_bytes - 1] != line_delim {
                                out.write_all(&[line_delim])?;
                            }
                            c = line_delim as i32;
                        }
                        continue;
                    }

                    if rp.print_kth(1) {
                        // print field without trailing delimiter
                        out.write_all(&field_1_buffer[..n_bytes - 1])?;
                        if delim == line_delim {
                            if let Some(last_c) = stream.getc() {
                                stream.ungetc(last_c);
                                found_any_selected_field = true;
                            }
                        } else {
                            found_any_selected_field = true;
                        }
                    }
                    rp.next_item(&mut field_idx);
                }
            }
        }

        let mut prev_c = c;

        if rp.print_kth(field_idx) {
            if found_any_selected_field {
                out.write_all(out_delim)?;
            }
            found_any_selected_field = true;
            loop {
                match stream.getc() {
                    Some(b) if b != delim && b != line_delim => {
                        out.write_all(&[b])?;
                        prev_c = b as i32;
                    }
                    Some(b) => {
                        c = b as i32;
                        break;
                    }
                    None => {
                        c = -1;
                        break;
                    }
                }
            }
        } else {
            loop {
                match stream.getc() {
                    Some(b) if b != delim && b != line_delim => {
                        prev_c = b as i32;
                    }
                    Some(b) => {
                        c = b as i32;
                        break;
                    }
                    None => {
                        c = -1;
                        break;
                    }
                }
            }
        }

        // With -d'\n' don't treat the last '\n' as a delimiter.
        if delim == line_delim && c == delim as i32 {
            match stream.getc() {
                Some(last_c) => stream.ungetc(last_c),
                None => c = -1,
            }
        }

        if c == delim as i32 {
            rp.next_item(&mut field_idx);
        } else if c == line_delim as i32 || c == -1 {
            if (found_any_selected_field || !(suppress_non_delimited && field_idx == 1))
                && (c == line_delim as i32 || prev_c != line_delim as i32 || delim == line_delim)
            {
                out.write_all(&[line_delim])?;
            }
            if c == -1 {
                break;
            }
            field_idx = 1;
            rp.reset();
            found_any_selected_field = false;
        }
    }
    Ok(())
}
