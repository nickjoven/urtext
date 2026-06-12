//! urtext CLI — content in, bytes out.
//!
//! ```text
//! urtext <files...>          normalize each file to stdout
//! urtext --check <files...>  exit 1 if any file is not canonical (lint mode)
//! urtext --write <files...>  rewrite files in place to canonical form
//! urtext                     stdin → stdout
//! ```
//!
//! Exit codes follow the gate contract: 0 clean, 1 non-canonical (--check), 2 usage/IO.

use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mode, files): (&str, &[String]) = match args.first().map(String::as_str) {
        Some("--check") => ("check", &args[1..]),
        Some("--write") => ("write", &args[1..]),
        Some(f) if f.starts_with("--") => {
            eprintln!("usage: urtext [--check|--write] [files...]");
            return ExitCode::from(2);
        }
        _ => ("print", &args[..]),
    };

    if files.is_empty() {
        if mode != "print" {
            eprintln!("urtext: {mode} mode requires file arguments");
            return ExitCode::from(2);
        }
        let mut input = Vec::new();
        if std::io::stdin().read_to_end(&mut input).is_err() {
            return ExitCode::from(2);
        }
        return match urtext::normalize_bytes(&input) {
            Ok(bytes) => {
                use std::io::Write;
                let _ = std::io::stdout().write_all(&bytes);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("urtext: {e}");
                ExitCode::from(2)
            }
        };
    }

    let mut dirty = 0usize;
    for path in files {
        let input = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("urtext: {path}: {e}");
                return ExitCode::from(2);
            }
        };
        let canonical = match urtext::normalize_bytes(&input) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("urtext: {path}: {e}");
                return ExitCode::from(2);
            }
        };
        match mode {
            "print" => {
                use std::io::Write;
                let _ = std::io::stdout().write_all(&canonical);
            }
            "check" => {
                if canonical != input {
                    println!("{path}");
                    dirty += 1;
                }
            }
            "write" => {
                if canonical != input {
                    if let Err(e) = std::fs::write(path, &canonical) {
                        eprintln!("urtext: {path}: {e}");
                        return ExitCode::from(2);
                    }
                    dirty += 1;
                }
            }
            _ => unreachable!(),
        }
    }
    if mode == "check" && dirty > 0 {
        eprintln!("urtext: {dirty} file(s) not canonical");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
