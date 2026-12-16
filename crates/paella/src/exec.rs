//! Subprocesses: argument vectors only (never a shell), a cleared
//! environment plus named variables, a controlled working directory, a
//! deadline, and cancellation that kills the whole process group.

use crate::report::{redact_arg, redact_text, CommandRecord};
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static CANCELLED: AtomicBool = AtomicBool::new(false);

pub fn cancelled() -> bool {
    CANCELLED.load(Ordering::SeqCst)
}

pub fn request_cancel() {
    CANCELLED.store(true, Ordering::SeqCst);
}

extern "C" fn on_signal(_: libc::c_int) {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Route SIGINT and SIGTERM to the cancellation flag, so a build stops at
/// the next check, kills its child and still writes its report.
pub fn install_signal_handlers() {
    // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }
}

/// Logs larger than this keep their head and tail only.
pub const MAX_LOG_BYTES: u64 = 4 << 20;

#[derive(Debug, Clone)]
pub struct Cmd {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(String, OsString)>,
    pub timeout: Duration,
    /// File stem for `<logs>/<label>.stdout` and `.stderr`.
    pub label: String,
}

impl Cmd {
    pub fn new(program: impl Into<PathBuf>, cwd: &Path, label: &str, timeout: Duration) -> Self {
        Cmd {
            program: program.into(),
            args: Vec::new(),
            cwd: cwd.to_path_buf(),
            env: Vec::new(),
            timeout,
            label: label.into(),
        }
    }
    pub fn arg(mut self, a: impl Into<OsString>) -> Self {
        self.args.push(a.into());
        self
    }
    pub fn args<I: IntoIterator<Item = S>, S: Into<OsString>>(mut self, it: I) -> Self {
        self.args.extend(it.into_iter().map(Into::into));
        self
    }
    pub fn env(mut self, k: &str, v: impl Into<OsString>) -> Self {
        self.env.push((k.into(), v.into()));
        self
    }
}

#[derive(Debug)]
pub struct Ran {
    pub record: CommandRecord,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    pub fn ok(&self) -> bool {
        self.record.exit_code == Some(0) && !self.record.timed_out && !self.record.cancelled
    }
}

/// Run `cmd`, logging to `logs`. Never interprets the arguments.
pub fn run(cmd: &Cmd, logs: &Path) -> Result<Ran, String> {
    fs::create_dir_all(logs).map_err(|e| format!("{}: {e}", logs.display()))?;
    let out_path = logs.join(format!("{}.stdout", cmd.label));
    let err_path = logs.join(format!("{}.stderr", cmd.label));
    let out = fs::File::create(&out_path).map_err(|e| format!("{}: {e}", out_path.display()))?;
    let err = fs::File::create(&err_path).map_err(|e| format!("{}: {e}", err_path.display()))?;

    let mut c = Command::new(&cmd.program);
    c.args(&cmd.args)
        .current_dir(&cmd.cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .process_group(0);
    for (k, v) in &cmd.env {
        c.env(k, v);
    }
    let mut argv = vec![cmd.program.display().to_string()];
    argv.extend(cmd.args.iter().map(|a| redact_arg(&a.to_string_lossy())));
    let env_names: Vec<String> = ["PATH", "LC_ALL"]
        .iter()
        .map(|s| s.to_string())
        .chain(
            cmd.env
                .iter()
                .map(|(k, v)| redact_arg(&format!("{k}={}", v.to_string_lossy()))),
        )
        .collect();

    let start = Instant::now();
    let mut child = match c.spawn() {
        Ok(child) => child,
        Err(e) => {
            let record = CommandRecord {
                argv,
                cwd: cmd.cwd.display().to_string(),
                env: env_names,
                exit_code: None,
                signal: None,
                timed_out: false,
                cancelled: false,
                duration_ms: 0,
                stdout_log: None,
                stderr_log: None,
                stderr_excerpt: format!("spawn failed: {e}"),
            };
            return Ok(Ran {
                record,
                stdout: String::new(),
                stderr: format!("spawn failed: {e}"),
            });
        }
    };
    let pid = child.id() as i32;
    let (mut timed_out, mut was_cancelled) = (false, false);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {}
            Err(e) => return Err(format!("waiting for {}: {e}", cmd.program.display())),
        }
        if start.elapsed() > cmd.timeout {
            timed_out = true;
        } else if cancelled() {
            was_cancelled = true;
        }
        if timed_out || was_cancelled {
            // SAFETY: negative pid targets the child's own process group.
            unsafe { libc::kill(-pid, libc::SIGKILL) };
            break child.wait().ok();
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let duration_ms = start.elapsed().as_millis() as u64;
    bound_log(&out_path);
    bound_log(&err_path);
    let stdout = read_lossy(&out_path);
    let stderr = read_lossy(&err_path);
    let record = CommandRecord {
        argv,
        cwd: cmd.cwd.display().to_string(),
        env: env_names,
        exit_code: status.and_then(|s| s.code()),
        signal: status.and_then(|s| s.signal()),
        timed_out,
        cancelled: was_cancelled,
        duration_ms,
        stdout_log: Some(out_path.display().to_string()),
        stderr_log: Some(err_path.display().to_string()),
        stderr_excerpt: excerpt(&stderr, &stdout),
    };
    Ok(Ran {
        record,
        stdout,
        stderr,
    })
}

fn read_lossy(p: &Path) -> String {
    fs::read(p)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

/// The last 40 lines of stderr (or stdout when stderr is empty), redacted.
fn excerpt(stderr: &str, stdout: &str) -> String {
    let src = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let lines: Vec<&str> = src.lines().collect();
    let tail = &lines[lines.len().saturating_sub(40)..];
    let mut s = redact_text(&tail.join("\n"));
    if s.len() > 8192 {
        let cut = s.len() - 8192;
        let cut = (cut..s.len())
            .find(|i| s.is_char_boundary(*i))
            .unwrap_or(s.len());
        s = s[cut..].to_string();
    }
    s
}

/// Keep the head and tail of an oversized log, so a runaway tool cannot
/// fill the disk through Paella's own diagnostics.
fn bound_log(p: &Path) {
    let Ok(meta) = fs::metadata(p) else { return };
    if meta.len() <= MAX_LOG_BYTES {
        return;
    }
    let half = (MAX_LOG_BYTES / 2) as usize;
    let mut f = match fs::File::open(p) {
        Ok(f) => f,
        Err(_) => return,
    };
    let mut head = vec![0u8; half];
    let mut tail = vec![0u8; half];
    if f.read_exact(&mut head).is_err()
        || f.seek(SeekFrom::End(-(half as i64))).is_err()
        || f.read_exact(&mut tail).is_err()
    {
        return;
    }
    let mut out = head;
    out.extend_from_slice(
        format!("\n[paella: {} bytes omitted]\n", meta.len() - MAX_LOG_BYTES).as_bytes(),
    );
    out.extend_from_slice(&tail);
    let _ = fs::write(p, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("paella-exec-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn environment_is_cleared_and_args_are_not_shell_interpreted() {
        let d = tmp("env");
        std::env::set_var("PAELLA_LEAK_CHECK", "leaked");
        let cmd = Cmd::new("/bin/sh", &d, "env", Duration::from_secs(10))
            .arg("-c")
            .arg("echo \"$PAELLA_LEAK_CHECK|$1\"")
            .arg("sh")
            .arg("$(touch pwned);x");
        let ran = run(&cmd, &d.join("logs")).unwrap();
        assert!(ran.ok());
        assert_eq!(ran.stdout.trim(), "|$(touch pwned);x");
        assert!(!d.join("pwned").exists());
    }

    #[test]
    fn timeout_kills_the_process_group() {
        let d = tmp("timeout");
        let cmd = Cmd::new("/bin/sh", &d, "sleep", Duration::from_millis(300))
            .arg("-c")
            .arg("sleep 30 & sleep 30");
        let t = Instant::now();
        let ran = run(&cmd, &d.join("logs")).unwrap();
        assert!(ran.record.timed_out);
        assert!(!ran.ok());
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn missing_program_is_recorded_not_panicked() {
        let d = tmp("missing");
        let cmd = Cmd::new(
            "/nonexistent/paella-tool",
            &d,
            "missing",
            Duration::from_secs(1),
        );
        let ran = run(&cmd, &d.join("logs")).unwrap();
        assert_eq!(ran.record.exit_code, None);
        assert!(ran.record.stderr_excerpt.contains("spawn failed"));
    }
}
