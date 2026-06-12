//! WASM wrapper over the real `urtext` crate. No reimplementation: every value
//! shown in the browser comes from `urtext::Rat`, `urtext::normalize`, and
//! `urtext::regions`/`to_rational`. The JS side passes UTF-8 in via `ualloc`,
//! calls an entry point, reads a JSON string out, then frees both buffers.
//!
//! ABI: strings cross as (ptr,len). Entry points return a u64 packing the
//! result as `(out_ptr << 32) | out_len`. Pointers are 32-bit (wasm32).

use std::alloc::{alloc, dealloc, Layout};
use urtext::{normalize, regions, to_rational, Rat, Region, RegionKind, Floor};

fn layout(len: usize) -> Layout {
    Layout::from_size_align(len.max(1), 1).unwrap()
}

/// Allocate `len` bytes for the JS side to write input into.
#[no_mangle]
pub extern "C" fn ualloc(len: usize) -> *mut u8 {
    unsafe { alloc(layout(len)) }
}

/// Free a buffer previously returned by `ualloc` or by an entry point's output.
#[no_mangle]
pub extern "C" fn ufree(ptr: *mut u8, len: usize) {
    unsafe { dealloc(ptr, layout(len)) }
}

/// Copy a String into a fresh wasm buffer and pack (ptr,len) into a u64.
fn emit(s: String) -> u64 {
    let bytes = s.into_bytes();
    let len = bytes.len();
    let ptr = unsafe { alloc(layout(len)) };
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, len) };
    ((ptr as u64) << 32) | (len as u64)
}

fn read<'a>(ptr: *const u8, len: usize) -> &'a str {
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(slice).unwrap_or("")
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

/// Exact decimal expansion of a reduced rational, with the repeating block
/// parenthesised. Every rational terminates or repeats; the cycle is found by
/// remembering remainders. Bounded by `max` fractional digits.
fn decimal_expansion(num: i128, den: i128, max: usize) -> String {
    if den == 0 {
        return "∞".into();
    }
    let neg = (num < 0) ^ (den < 0);
    let n = num.unsigned_abs();
    let d = den.unsigned_abs();
    let int_part = n / d;
    let mut rem = n % d;
    let mut s = String::new();
    if neg && (int_part != 0 || rem != 0) {
        s.push('-');
    }
    s.push_str(&int_part.to_string());
    if rem == 0 {
        return s;
    }
    s.push('.');
    let mut seen: Vec<(u128, usize)> = Vec::new();
    let mut frac = String::new();
    let mut repeat_at = None;
    while rem != 0 && frac.len() < max {
        if let Some(&(_, idx)) = seen.iter().find(|&&(r, _)| r == rem) {
            repeat_at = Some(idx);
            break;
        }
        seen.push((rem, frac.len()));
        rem *= 10;
        frac.push((b'0' + (rem / d) as u8) as char);
        rem %= d;
    }
    match repeat_at {
        Some(idx) => {
            s.push_str(&frac[..idx]);
            s.push('(');
            s.push_str(&frac[idx..]);
            s.push(')');
        }
        None => {
            s.push_str(&frac);
            if rem != 0 {
                s.push('…');
            }
        }
    }
    s
}

/// The naive f64 a user would get by typing the same operands into a calculator:
/// each operand rounded to the nearest f64, then the op applied in f64. Rust's
/// default f64 formatting prints the shortest round-tripping decimal, which is
/// exactly what exposes 0.1 + 0.2 = 0.30000000000000004.
fn naive_f64(a: &Rat, b: Option<&Rat>, op: char) -> f64 {
    let af = a.numerator() as f64 / a.denominator() as f64;
    match b {
        None => af,
        Some(b) => {
            let bf = b.numerator() as f64 / b.denominator() as f64;
            match op {
                '+' => af + bf,
                '-' => af - bf,
                '*' | 'x' => af * bf,
                '/' => af / bf,
                _ => af,
            }
        }
    }
}

fn err_json(input: &str, msg: &str) -> String {
    format!("{{\"ok\":false,\"input\":\"{}\",\"error\":\"{}\"}}", esc(input), esc(msg))
}

fn neg(r: &Rat) -> Result<Rat, String> {
    Rat::new(-r.numerator(), r.denominator()).map_err(|e| e.to_string())
}

fn recip(r: &Rat) -> Result<Rat, String> {
    Rat::new(r.denominator(), r.numerator()).map_err(|e| e.to_string())
}

fn eval_inner(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return err_json(input, "empty");
    }
    let toks: Vec<&str> = trimmed.split_whitespace().collect();
    let (a, b, op): (Rat, Option<Rat>, char) = match toks.len() {
        1 => match Rat::parse(toks[0]) {
            Ok(a) => (a, None, ' '),
            Err(e) => return err_json(input, &e.to_string()),
        },
        3 => {
            let op = toks[1].chars().next().unwrap_or(' ');
            if !matches!(op, '+' | '-' | '*' | 'x' | '/') {
                return err_json(input, "operator must be one of + - * /");
            }
            let a = match Rat::parse(toks[0]) {
                Ok(v) => v,
                Err(e) => return err_json(input, &format!("left: {e}")),
            };
            let b = match Rat::parse(toks[2]) {
                Ok(v) => v,
                Err(e) => return err_json(input, &format!("right: {e}")),
            };
            (a, Some(b), op)
        }
        _ => return err_json(input, "use a single number (3/5, 0.1, 2.06e-5) or  a OP b  with spaces"),
    };

    let result: Result<Rat, String> = match (&b, op) {
        (None, _) => Ok(a),
        (Some(b), '+') => a.checked_add(b).map_err(|e| e.to_string()),
        (Some(b), '-') => neg(b).and_then(|nb| a.checked_add(&nb).map_err(|e| e.to_string())),
        (Some(b), '*') | (Some(b), 'x') => a.checked_mul(b).map_err(|e| e.to_string()),
        (Some(b), '/') => recip(b).and_then(|rb| a.checked_mul(&rb).map_err(|e| e.to_string())),
        _ => Err("unreachable".into()),
    };

    let r = match result {
        Ok(r) => r,
        Err(e) => return err_json(input, &e),
    };

    let exact = r.reduced_string();
    let decimal = decimal_expansion(r.numerator(), r.denominator(), 40);
    let f = naive_f64(&a, b.as_ref(), op);
    let float_str = format!("{}", f);
    // Does the rounded-float path agree with the exact decimal?
    let exact_f = r.numerator() as f64 / r.denominator() as f64;
    let float_matches = f == exact_f && decimal == format!("{}", exact_f);

    let mut j = String::from("{\"ok\":true");
    j.push_str(&format!(",\"input\":\"{}\"", esc(input)));
    j.push_str(&format!(",\"a\":\"{}\"", esc(&a.reduced_string())));
    if let Some(b) = &b {
        j.push_str(&format!(",\"b\":\"{}\",\"op\":\"{}\"", esc(&b.reduced_string()), op));
    }
    j.push_str(&format!(",\"exact\":\"{}\"", esc(&exact)));
    j.push_str(&format!(",\"num\":\"{}\",\"den\":\"{}\"", r.numerator(), r.denominator()));
    j.push_str(&format!(",\"integer\":{}", r.is_integer()));
    j.push_str(&format!(",\"decimal\":\"{}\"", esc(&decimal)));
    j.push_str(&format!(",\"float\":\"{}\"", esc(&float_str)));
    j.push_str(&format!(",\"float_matches\":{}", float_matches));
    j.push('}');
    j
}

/// Entry point: evaluate a Rat expression. Input is the raw expression string.
#[no_mangle]
pub extern "C" fn eval_expr(ptr: *const u8, len: usize) -> u64 {
    let out = eval_inner(read(ptr, len));
    free_input(ptr, len);
    emit(out)
}

fn kind_str(k: &RegionKind) -> &'static str {
    match k {
        RegionKind::Frontmatter => "Frontmatter",
        RegionKind::Heading => "Heading",
        RegionKind::Prose => "Prose",
        RegionKind::ListItem => "ListItem",
        RegionKind::Blockquote => "Blockquote",
        RegionKind::Table => "Table",
        RegionKind::FencedCode => "FencedCode",
        RegionKind::IndentedCode => "IndentedCode",
        RegionKind::MathDisplay => "MathDisplay",
        RegionKind::MathInline => "MathInline",
        RegionKind::Number => "Number",
        RegionKind::Quantity => "Quantity",
        RegionKind::ThematicBreak => "ThematicBreak",
    }
}

fn floor_str(f: &Floor) -> &'static str {
    match f {
        Floor::F0 => "F0",
        Floor::F1 => "F1",
        Floor::F2 => "F2",
    }
}

fn analyze_inner(input: &str) -> String {
    let canonical = normalize(input);
    let regs: Vec<Region> = regions(input);
    let mut j = String::from("{");
    j.push_str(&format!("\"canonical\":\"{}\",\"regions\":[", esc(&canonical)));
    for (i, r) in regs.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        j.push_str(&format!(
            "{{\"kind\":\"{}\",\"floor\":\"{}\",\"text\":\"{}\"",
            kind_str(&r.kind),
            floor_str(&r.floor),
            esc(&r.text)
        ));
        if r.kind == RegionKind::Number {
            if let Some(rat) = to_rational(r) {
                j.push_str(&format!(
                    ",\"rat\":\"{}\",\"decimal\":\"{}\"",
                    esc(&rat.reduced_string()),
                    esc(&decimal_expansion(rat.numerator(), rat.denominator(), 24))
                ));
            }
        }
        j.push('}');
    }
    j.push_str("]}");
    j
}

/// Entry point: normalize text and return its typed regions (with F3 lift on
/// Number regions). Input is the raw document text.
#[no_mangle]
pub extern "C" fn analyze(ptr: *const u8, len: usize) -> u64 {
    let out = analyze_inner(read(ptr, len));
    free_input(ptr, len);
    emit(out)
}

fn free_input(ptr: *const u8, len: usize) {
    unsafe { dealloc(ptr as *mut u8, layout(len)) };
}
