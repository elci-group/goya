//! CLI: run the full Disparates pipeline over one application root.
//!
//! Usage:
//!
//! * `disparate run <app-root> <output-prefix> [map.json]`: an Electron
//!   application (GY-DISP-001).
//! * `disparate run-c <app-root> <output-prefix> [--map map.json] [--clang <path>] [--compile-db <path>] [-- <clang flags>]`:
//!   a C project (`goya-disparate-c`). The default map is the C capability
//!   map; clang flags are limited to `-I`, `-isystem`, `-D`, `-U` and
//!   `-std=`, with paths relative to `<app-root>`.
//!
//! Both run extraction, assessment (GY-COVERAGE/1) and deficit reporting in
//! one deterministic pass, writing `<prefix>.fair.json` (pre-assessment),
//! `<prefix>.assessed.fair.json` and `<prefix>.deficit.json` (all canonical
//! JSON), and printing a summary. Without a map, `run` applies the default
//! v1 map. Exit codes: 2 usage, 1 failure.

use goya_disparates::{Pipeline, RunOutput};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: disparate run <app-root> <output-prefix> [map.json]\n       \
disparate run-c <app-root> <output-prefix> [--map map.json] [--clang <path>] [--compile-db <path>] [-- <clang flags>]";

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn load(
    map_path: Option<&str>,
    default: fn() -> Result<Pipeline, String>,
) -> Result<Pipeline, ExitCode> {
    match map_path {
        Some(path) => goya_disparate_coverage::load_map(Path::new(path)).map(Pipeline::with_map),
        None => default(),
    }
    .map_err(|error| {
        eprintln!("capability map: {error}");
        ExitCode::from(1)
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("run") if (3..=4).contains(&args.len()) => {
            let pipeline = match load(args.get(3).map(String::as_str), || {
                Ok(Pipeline::default_map())
            }) {
                Ok(p) => p,
                Err(code) => return code,
            };
            pipeline
                .run(Path::new(&args[1]))
                .map(|o| (o, args[2].clone()))
        }
        Some("run-c") if args.len() >= 3 => {
            let (mut map, mut clang, mut flags) = (None::<String>, None::<PathBuf>, Vec::new());
            let mut compile_db: Option<PathBuf> = None;
            let mut rest = args[3..].iter();
            while let Some(arg) = rest.next() {
                match arg.as_str() {
                    "--map" if map.is_none() => match rest.next() {
                        Some(v) => map = Some(v.clone()),
                        None => return usage(),
                    },
                    "--clang" if clang.is_none() => match rest.next() {
                        Some(v) => clang = Some(PathBuf::from(v)),
                        None => return usage(),
                    },
                    "--compile-db" if compile_db.is_none() => match rest.next() {
                        Some(v) => compile_db = Some(PathBuf::from(v)),
                        None => return usage(),
                    },
                    "--" => flags.extend(rest.by_ref().cloned()),
                    _ => return usage(),
                }
            }
            let flags = match goya_disparate_c::Flags::parse(&flags) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("clang flags: {e}");
                    return ExitCode::from(2);
                }
            };
            let mut options = goya_disparate_c::Options {
                flags,
                compile_db,
                ..Default::default()
            };
            if let Some(c) = clang {
                options.clang = c;
            }
            let pipeline = match load(map.as_deref(), Pipeline::c_map) {
                Ok(p) => p,
                Err(code) => return code,
            };
            pipeline
                .run_c(Path::new(&args[1]), &options)
                .map(|o| (o, args[2].clone()))
        }
        _ => return usage(),
    };
    match result {
        Ok((output, prefix)) => report(&output, &prefix),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

fn report(output: &RunOutput, output_prefix: &str) -> ExitCode {
    // FAIR/2 records no project name; the manifest root identifies the app.
    println!("project: {}", output.fair.source.root);
    println!("elements: {}", output.fair.elements.len());
    for (status, count) in &output.deficit.totals {
        println!("total: {status} {count}");
    }
    println!(
        "upgraded: {} untouched: {}",
        output.upgraded, output.untouched
    );
    println!("deficits: {}", output.deficit.deficits.len());
    for entry in &output.deficit.deficits {
        let blocked: usize = entry.kinds.values().sum();
        println!("deficit: {} {blocked}", entry.reason);
    }
    for (suffix, body) in [
        ("fair.json", output.fair.canonical_json()),
        ("assessed.fair.json", output.assessed.canonical_json()),
        ("deficit.json", output.deficit.canonical_json()),
    ] {
        let path = format!("{output_prefix}.{suffix}");
        if let Err(error) = std::fs::write(Path::new(&path), body) {
            eprintln!("writing {path}: {error}");
            return ExitCode::from(1);
        }
        println!("written: {path}");
    }
    ExitCode::SUCCESS
}
