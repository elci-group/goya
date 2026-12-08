//! `goya-disparate-c extract <dir> [--root-label <label>] [--clang <path>] [--compile-db <compile_commands.json>] [--summary] [-- <flags>]`
//!
//! Writes canonical GY-FAIR/2 JSON to stdout. Flags after `--` go to clang
//! and must be `-I`, `-isystem`, `-iquote`, `-idirafter`, `-include`,
//! `-imacros`, `-D`, `-U` or `-std=`; paths in them are relative to `<dir>`.
//! With `--compile-db`, each file's admitted flags come from the database
//! and the flags after `--` are appended. With `--summary`, per-kind and per-status counts go
//! to stderr. Exit codes: 0 done, 2 usage, 3 i/o, 4 invalid input or budget
//! exceeded, 5 the extractor produced an invalid document, 6 clang missing
//! or unusable.

use goya_disparate_c::{extract, ExtractError, Flags, Options};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: goya-disparate-c extract <dir> [--root-label <label>] [--clang <path>] [--compile-db <path>] [--summary] [-- <clang flags>]";

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("extract") {
        return usage();
    }
    let (mut dir, mut label, mut clang, mut summary) =
        (None::<PathBuf>, None::<String>, None::<PathBuf>, false);
    let mut clang_flags = Vec::new();
    let mut compile_db: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => {
                clang_flags.extend(args.by_ref());
            }
            "--root-label" if label.is_none() => match args.next() {
                Some(v) => label = Some(v),
                None => return usage(),
            },
            "--clang" if clang.is_none() => match args.next() {
                Some(v) => clang = Some(PathBuf::from(v)),
                None => return usage(),
            },
            "--compile-db" if compile_db.is_none() => match args.next() {
                Some(v) => compile_db = Some(PathBuf::from(v)),
                None => return usage(),
            },
            "--summary" => summary = true,
            _ if dir.is_none() && !arg.starts_with('-') => dir = Some(PathBuf::from(arg)),
            _ => return usage(),
        }
    }
    let Some(dir) = dir else { return usage() };
    let flags = match Flags::parse(&clang_flags) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("goya-disparate-c: {e}");
            return ExitCode::from(2);
        }
    };
    let label = label.unwrap_or_else(|| dir.display().to_string());
    let mut opts = Options {
        flags,
        compile_db,
        ..Options::default()
    };
    if let Some(c) = clang {
        opts.clang = c;
    }
    match extract(&dir, &label, &opts) {
        Ok(doc) => {
            println!("{}", doc.canonical_json());
            if summary {
                let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                for e in &doc.elements {
                    let kind = serde_json::to_value(e.kind)
                        .ok()
                        .and_then(|v| v.as_str().map(String::from))
                        .unwrap_or_default();
                    let status = serde_json::to_value(e.representability.status)
                        .ok()
                        .and_then(|v| v.as_str().map(String::from))
                        .unwrap_or_default();
                    *counts.entry(format!("{kind} {status}")).or_default() += 1;
                }
                for (k, n) in counts {
                    eprintln!("{n:>6}  {k}");
                }
                eprintln!("{:>6}  relationships", doc.relationships.len());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("goya-disparate-c: {e}");
            ExitCode::from(match e {
                ExtractError::Io(_) => 3,
                ExtractError::Invalid(_) | ExtractError::Budget(_) => 4,
                ExtractError::Validation(_) => 5,
                ExtractError::Clang(_) => 6,
            })
        }
    }
}
