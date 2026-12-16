//! `paella` command line. Every invocation ends with a report: JSON on
//! stdout with `--json` (summary on stderr), the summary on stdout otherwise.

use paella::pipeline::{self, Request};
use paella::report::{Diagnostic, ExitClass, Outcome, Report, StageId, StageOutcome};
use std::path::PathBuf;
use std::time::Duration;

const USAGE: &str = "usage:
  paella doctor  [--target ps4] [--toolchain-profile FILE] [--no-cache] [--json]
  paella build   APP [--target ps4|host] [--format pkg|executable|bundle] [--profile debug|release]
                 [--out DIR] [--toolchain-profile FILE] [--stage-timeout SECS] [--timeout SECS]
                 [--jobs N] [--keep-failed N] [--min-disk-mib N] [--min-memory-mib N]
                 [--migrate-identity] [--json]
  paella verify  PKG [--content-id ID] [--json]
  paella explain REPORT.json";

fn emit(report: &Report, json: bool) -> ! {
    if let Err(e) = report.check_invariants() {
        eprintln!("paella: internal error: report invariant violated: {e}");
    }
    if json {
        print!("{}", report.to_json());
        eprint!("{}", report.to_text());
    } else {
        print!("{}", report.to_text());
    }
    // A build whose report could not be written anywhere still leaves
    // structured evidence on stderr.
    if report.command == "build" && report.report_dir.is_none() && !json {
        eprint!("{}", report.to_json());
    }
    std::process::exit(report.exit_code)
}

fn usage_error(command: &str, msg: String, json: bool) -> ! {
    let mut r = Report::new(command, paella::util::new_build_id());
    r.outcome = if command == "build" {
        Outcome::BuildFailed
    } else {
        Outcome::DoctorFailed
    };
    r.exit_code = ExitClass::Config.code();
    r.failed_stage = Some(StageId::S00);
    r.stage(StageId::S00).outcome = StageOutcome::Failed;
    r.diagnostics
        .push(Diagnostic::new(ExitClass::Config, StageId::S00, 1, msg).fix(USAGE.to_string()));
    r.finished_at = Some(paella::util::now());
    emit(&r, json)
}

fn main() {
    paella::exec::install_signal_handlers();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let Some(cmd) = args.first().cloned() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let mut positional = Vec::new();
    let mut opts: Vec<(String, Option<String>)> = Vec::new();
    let takes_value = [
        "--target",
        "--format",
        "--profile",
        "--out",
        "--toolchain-profile",
        "--stage-timeout",
        "--timeout",
        "--jobs",
        "--keep-failed",
        "--min-disk-mib",
        "--min-memory-mib",
        "--content-id",
    ];
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        if takes_value.contains(&a.as_str()) {
            match it.next() {
                Some(v) => opts.push((a.clone(), Some(v.clone()))),
                None => usage_error(&cmd, format!("{a} needs a value"), json),
            }
        } else if let Some((k, v)) = a.split_once('=').filter(|(k, _)| takes_value.contains(k)) {
            opts.push((k.to_string(), Some(v.to_string())));
        } else if a.starts_with("--") {
            if !["--json", "--migrate-identity", "--no-cache"].contains(&a.as_str()) {
                usage_error(&cmd, format!("unknown option {a}"), json);
            }
            opts.push((a.clone(), None));
        } else {
            positional.push(a.clone());
        }
    }
    let opt = |k: &str| {
        opts.iter()
            .rev()
            .find(|(n, _)| n == k)
            .and_then(|(_, v)| v.clone())
    };
    let flag = |k: &str| opts.iter().any(|(n, _)| n == k);
    let num = |k: &str, d: u64| -> u64 {
        match opt(k) {
            None => d,
            Some(v) => v.parse().unwrap_or_else(|_| {
                usage_error(&cmd, format!("{k} expects a number, got `{v}`"), json)
            }),
        }
    };
    match cmd.as_str() {
        "doctor" => {
            let target = opt("--target").unwrap_or_else(|| "ps4".into());
            let r = pipeline::doctor(
                &target,
                opt("--toolchain-profile").map(PathBuf::from).as_deref(),
                &std::env::temp_dir(),
                flag("--no-cache"),
            );
            emit(&r, json)
        }
        "build" => {
            if positional.len() != 1 {
                usage_error(
                    "build",
                    "build takes exactly one APP directory or manifest".into(),
                    json,
                );
            }
            let target = opt("--target").unwrap_or_else(|| "ps4".into());
            let format = opt("--format").unwrap_or_else(|| {
                if target == "host" {
                    "executable".into()
                } else {
                    "pkg".into()
                }
            });
            let req = Request {
                app: PathBuf::from(&positional[0]),
                target,
                format,
                profile: opt("--profile").unwrap_or_else(|| "debug".into()),
                out: PathBuf::from(opt("--out").unwrap_or_else(|| "dist".into())),
                toolchain_profile: opt("--toolchain-profile").map(PathBuf::from),
                stage_timeout: Duration::from_secs(num("--stage-timeout", 900)),
                total_timeout: Duration::from_secs(num("--timeout", 3600)),
                jobs: num(
                    "--jobs",
                    std::thread::available_parallelism()
                        .map(|n| n.get() as u64)
                        .unwrap_or(2)
                        .min(8),
                )
                .max(1) as usize,
                migrate_identity: flag("--migrate-identity"),
                min_disk: num("--min-disk-mib", 512) << 20,
                min_memory: num("--min-memory-mib", 512) << 20,
                keep_failed: num("--keep-failed", 20) as usize,
                tool_doubles: Vec::new(),
            };
            emit(&pipeline::build(&req), json)
        }
        "verify" => {
            if positional.len() != 1 {
                usage_error("verify", "verify takes exactly one PKG".into(), json);
            }
            emit(
                &pipeline::verify_file(
                    &PathBuf::from(&positional[0]),
                    opt("--content-id").as_deref(),
                ),
                json,
            )
        }
        "explain" => {
            if positional.len() != 1 {
                eprintln!("{USAGE}");
                std::process::exit(2);
            }
            match std::fs::read_to_string(&positional[0])
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<Report>(&t).map_err(|e| e.to_string()))
            {
                Ok(r) => {
                    print!("{}", r.to_text());
                    if r.schema_version != paella::report::SCHEMA_VERSION {
                        eprintln!(
                            "note: report schema {} (this paella reads {})",
                            r.schema_version,
                            paella::report::SCHEMA_VERSION
                        );
                    }
                    std::process::exit(0)
                }
                Err(e) => {
                    eprintln!("paella explain: {}: {e}", positional[0]);
                    std::process::exit(2)
                }
            }
        }
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            std::process::exit(0)
        }
        other => usage_error(other, format!("unknown command `{other}`"), json),
    }
}
