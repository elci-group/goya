//! Running clang. Clang is used as a parser only: `-fsyntax-only` with a JSON
//! AST dump. It compiles nothing, links nothing and runs nothing from the
//! input. The environment is cleared, so `CPATH` and the like cannot change
//! what it reads, and the working directory is the extraction root.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The clang that will be run, and what it says it is.
#[derive(Debug, Clone)]
pub struct Clang {
    pub program: PathBuf,
    /// `X.Y.Z` from `clang version X.Y.Z`.
    pub version: String,
    /// The default target triple, which decides the system headers.
    pub target: String,
}

/// What one clang run produced.
pub struct Output {
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Clang {
    /// Probes `program` for its version and target.
    pub fn probe(program: &Path) -> Result<Clang, String> {
        let program = &resolve(program)?;
        let limits = (Duration::from_secs(30), 1 << 16);
        let v = run(program, &["--version"], None, limits)?;
        let text = String::from_utf8_lossy(&v.stdout).into_owned();
        let version = text
            .split_whitespace()
            .skip_while(|w| *w != "version")
            .nth(1)
            .filter(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
            .ok_or_else(|| format!("{} did not report a clang version", program.display()))?
            .to_string();
        if !text.contains("clang") {
            return Err(format!("{} is not clang", program.display()));
        }
        let t = run(program, &["-print-target-triple"], None, limits)?;
        let target = String::from_utf8_lossy(&t.stdout).trim().to_string();
        if target.is_empty()
            || !target
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            return Err(format!("unusable target triple {target:?}"));
        }
        Ok(Clang {
            program: program.to_path_buf(),
            version,
            target,
        })
    }

    /// Dumps the AST of `file` (relative to `cwd`) as JSON.
    pub fn ast(
        &self,
        cwd: &Path,
        file: &str,
        flags: &[String],
        timeout: Duration,
        max_bytes: usize,
    ) -> Result<Output, String> {
        let mut args: Vec<String> = vec![
            "-x".into(),
            "c".into(),
            "-fsyntax-only".into(),
            "-fno-color-diagnostics".into(),
            "-w".into(),
            "-Xclang".into(),
            "-ast-dump=json".into(),
        ];
        args.extend(flags.iter().cloned());
        // "./" keeps a file named like a flag from being read as one.
        args.push(format!("./{file}"));
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        run(&self.program, &refs, Some(cwd), (timeout, max_bytes))
    }
}

/// Finds a bare program name on the caller's `PATH`. Clang itself runs with
/// an empty environment, so the lookup cannot be left to it.
fn resolve(program: &Path) -> Result<PathBuf, String> {
    if program.components().count() > 1 {
        return Ok(program.to_path_buf());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("{} is not on PATH", program.display()))
}

fn run(
    program: &Path,
    args: &[&str],
    cwd: Option<&Path>,
    (timeout, max_bytes): (Duration, usize),
) -> Result<Output, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", program.display()))?;
    let mut out = child.stdout.take().ok_or("no stdout")?;
    let mut err = child.stderr.take().ok_or("no stderr")?;
    // Read both pipes on threads so a full stderr cannot stall clang. Each
    // read stops one byte past the cap, which is how overflow is detected.
    let cap = max_bytes as u64 + 1;
    let out_t = std::thread::spawn(move || {
        let mut v = Vec::new();
        (&mut out).take(cap).read_to_end(&mut v).map(|_| v)
    });
    let err_t = std::thread::spawn(move || {
        let mut v = Vec::new();
        (&mut err).take(1 << 20).read_to_end(&mut v).map(|_| v)
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("clang exceeded {}s", timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stdout = out_t
        .join()
        .map_err(|_| "stdout reader panicked")?
        .map_err(|e| e.to_string())?;
    let stderr = err_t
        .join()
        .map_err(|_| "stderr reader panicked")?
        .map_err(|e| e.to_string())?;
    if stdout.len() > max_bytes {
        return Err(format!("clang output exceeded {max_bytes} bytes"));
    }
    Ok(Output {
        success: status.success(),
        stdout,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

/// The first `error:` diagnostic, as `(file, line, message)`.
pub fn first_error(stderr: &str) -> Option<(String, u64, String)> {
    stderr.lines().find_map(|l| {
        let (loc, msg) = l
            .split_once(": error: ")
            .or_else(|| l.split_once(": fatal error: "))?;
        let mut parts = loc.rsplitn(3, ':');
        let _col = parts.next()?;
        let line = parts.next()?.parse().ok()?;
        let file = parts.next()?.trim_start_matches("./").to_string();
        Some((file, line, msg.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_first_error() {
        let e = "./a.c:3:9: warning: w\n./a.c:4:2: error: expected ';'\nb.h:1:1: error: other\n";
        assert_eq!(
            first_error("./m.c:1:10: fatal error: 'x.h' file not found").map(|e| e.1),
            Some(1)
        );
        assert_eq!(
            first_error(e),
            Some(("a.c".into(), 4, "expected ';'".into()))
        );
        assert_eq!(first_error("fatal\n"), None);
    }
}
