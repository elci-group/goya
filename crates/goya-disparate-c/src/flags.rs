//! Compiler flags the extractor will pass to clang.
//!
//! Only flags that change what the preprocessor reads are admitted: include
//! directories, forced includes, macro definitions and the language
//! standard. A clang flag can load code (`-fplugin`, `-Xclang -load`),
//! write files (`-o`, `-MF`) or change the dump, so nothing else reaches
//! clang.
//!
//! Flags typed by the user are parsed strictly: one flag outside the list
//! stops extraction. Flags from a compile database are filtered: admitted
//! ones are kept, with paths rebased to the extraction root, and the rest
//! are dropped and reported (see [`from_compile_command`]).

use std::path::{Component, Path, PathBuf};

/// Language standards accepted for `-std=`.
const STANDARDS: &[&str] = &[
    "c89", "c90", "c99", "c11", "c17", "c18", "c2x", "c23", "gnu89", "gnu90", "gnu99", "gnu11",
    "gnu17", "gnu18", "gnu2x", "gnu23",
];

/// Admitted flags taking a value, and whether the value is a path.
/// Longer names come first, so `-isystem` is not read as `-i` + `system`.
const ADMITTED: &[(&str, bool)] = &[
    ("-idirafter", true),
    ("-isystem", true),
    ("-imacros", true),
    ("-include", true),
    ("-iquote", true),
    ("-I", true),
    ("-D", false),
    ("-U", false),
];

/// Flags that take a separate value which is not admitted, so the value is
/// dropped with the flag when filtering a compile command.
const DROPPED_WITH_VALUE: &[&str] = &[
    "-o",
    "-MF",
    "-MT",
    "-MQ",
    "-MJ",
    "-x",
    "-target",
    "--target",
    "-arch",
    "-isysroot",
    "--sysroot",
    "-Xclang",
    "-Xpreprocessor",
    "-Xassembler",
    "-Xlinker",
    "-T",
    "-z",
    "-u",
    "-e",
    "-L",
    "-l",
    "-include-pch",
];

/// The standard used when none is given. Stated explicitly so the result
/// does not depend on the compiler's own default.
pub const DEFAULT_STD: &str = "gnu17";

/// Admitted flags, in a canonical two-token form (`-I`, `dir`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flags {
    pairs: Vec<(&'static str, String)>,
    std: String,
    std_explicit: bool,
}

impl Default for Flags {
    fn default() -> Self {
        Flags {
            pairs: Vec::new(),
            std: DEFAULT_STD.to_string(),
            std_explicit: false,
        }
    }
}

/// Splits an admitted flag into its canonical name and attached value.
fn admitted(arg: &str) -> Option<(&'static str, bool, &str)> {
    ADMITTED
        .iter()
        .find_map(|(name, path)| arg.strip_prefix(name).map(|rest| (*name, *path, rest)))
}

fn check_value(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.starts_with('-') {
        return Err(format!(
            "{name} value {value:?} is empty or looks like a flag"
        ));
    }
    if value.contains('\0') {
        return Err(format!("{name} value contains NUL"));
    }
    Ok(())
}

fn check_std(std: &str) -> Result<(), String> {
    if STANDARDS.contains(&std) {
        Ok(())
    } else {
        Err(format!("unsupported language standard {std:?}"))
    }
}

impl Flags {
    /// Parses flags written as on a clang command line. `-I dir` and
    /// `-Idir` are both accepted. Any other flag is an error.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Flags, String> {
        let mut flags = Flags::default();
        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_ref();
            if let Some(std) = arg.strip_prefix("-std=") {
                check_std(std)?;
                if flags.std_explicit {
                    return Err("-std= given twice".into());
                }
                flags.std = std.to_string();
                flags.std_explicit = true;
                i += 1;
                continue;
            }
            let Some((name, _, attached)) = admitted(arg) else {
                return Err(format!(
                    "flag {arg:?} is not admitted (only -I, -isystem, -iquote, -idirafter, -include, \
                     -imacros, -D, -U and -std=)"
                ));
            };
            let value = if attached.is_empty() {
                i += 2;
                args.get(i - 1)
                    .map(|v| v.as_ref().to_string())
                    .ok_or_else(|| format!("{name} needs a value"))?
            } else {
                i += 1;
                attached.to_string()
            };
            check_value(name, &value)?;
            flags.pairs.push((name, value));
        }
        Ok(flags)
    }

    /// The language standard.
    pub fn std(&self) -> &str {
        &self.std
    }

    /// These flags followed by `extra`. `extra`'s standard wins when it
    /// states one.
    pub fn then(&self, extra: &Flags) -> Flags {
        let mut out = self.clone();
        out.pairs.extend(extra.pairs.iter().cloned());
        if extra.std_explicit {
            out.std = extra.std.clone();
            out.std_explicit = true;
        }
        out
    }

    /// Arguments for clang, in the order given.
    pub fn to_args(&self) -> Vec<String> {
        let mut out = vec![format!("-std={}", self.std)];
        for (name, value) in &self.pairs {
            out.push((*name).to_string());
            out.push(value.clone());
        }
        out
    }
}

/// A compile command after filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filtered {
    pub flags: Flags,
    /// Dropped flags, by name. Values are not kept: they may be output
    /// paths or long and machine-specific.
    pub dropped: Vec<String>,
}

/// Filters one compile command's arguments (`argv[0]` is the compiler).
/// Path values are rebased from `directory` to `root`: relative to the
/// root when inside it, absolute otherwise. `source` is the command's input
/// file, which is not a flag.
pub fn from_compile_command(args: &[String], directory: &Path, root: &Path) -> Filtered {
    let mut flags = Flags::default();
    let mut dropped = Vec::new();
    let mut i = 1;
    while i < args.len() {
        let arg = args[i].as_str();
        i += 1;
        if let Some(std) = arg.strip_prefix("-std=") {
            if check_std(std).is_ok() {
                flags.std = std.to_string();
                flags.std_explicit = true;
            } else {
                dropped.push(arg.to_string());
            }
            continue;
        }
        if DROPPED_WITH_VALUE.contains(&arg) {
            i += 1;
            dropped.push(arg.to_string());
            continue;
        }
        if let Some((name, is_path, attached)) = admitted(arg) {
            let value = if attached.is_empty() {
                i += 1;
                args.get(i - 1).cloned().unwrap_or_default()
            } else {
                attached.to_string()
            };
            if check_value(name, &value).is_err() {
                dropped.push(name.to_string());
                continue;
            }
            let value = if is_path {
                rebase(&value, directory, root)
            } else {
                value
            };
            flags.pairs.push((name, value));
            continue;
        }
        if !arg.starts_with('-') {
            continue; // an input or output file
        }
        let name = arg.split_once('=').map_or(arg, |(n, _)| n);
        dropped.push(name.to_string());
    }
    dropped.sort();
    dropped.dedup();
    Filtered { flags, dropped }
}

/// Lexical normalisation: removes `.` and resolves `..` without touching
/// the filesystem.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

fn rebase(value: &str, directory: &Path, root: &Path) -> String {
    let abs = lexical(&directory.join(value));
    match abs.strip_prefix(root) {
        Ok(rel) if rel.as_os_str().is_empty() => ".".to_string(),
        Ok(rel) => rel.to_string_lossy().into_owned(),
        Err(_) => abs.to_string_lossy().into_owned(),
    }
}

/// Splits a shell command line the way a POSIX shell would for words:
/// whitespace separates; single quotes are literal; double quotes allow
/// `\"`, `\\`, `\$` and `` \` ``; a backslash outside quotes escapes the
/// next character. Nothing is expanded.
pub fn shell_split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => word.push(ch),
                        None => return Err("unterminated single quote".into()),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(ch @ ('"' | '\\' | '$' | '`')) => word.push(ch),
                            Some('\n') => {}
                            Some(ch) => {
                                word.push('\\');
                                word.push(ch);
                            }
                            None => return Err("unterminated double quote".into()),
                        },
                        Some(ch) => word.push(ch),
                        None => return Err("unterminated double quote".into()),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some('\n') => {}
                    Some(ch) => word.push(ch),
                    None => return Err("trailing backslash".into()),
                }
            }
            ch => {
                in_word = true;
                word.push(ch);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_include_define_and_std() {
        let f = Flags::parse(&[
            "-Iinc", "-isystem", "../sys", "-DX=1", "-U", "Y", "-std=c11",
        ])
        .unwrap();
        assert_eq!(
            f.to_args(),
            ["-std=c11", "-I", "inc", "-isystem", "../sys", "-D", "X=1", "-U", "Y"]
        );
        let g = Flags::parse(&[
            "-iquote",
            "q",
            "-idirafter",
            "a",
            "-include",
            "cfg.h",
            "-imacros",
            "m.h",
        ])
        .unwrap();
        assert_eq!(
            g.to_args()[1..],
            [
                "-iquote",
                "q",
                "-idirafter",
                "a",
                "-include",
                "cfg.h",
                "-imacros",
                "m.h"
            ]
        );
    }

    #[test]
    fn default_std_is_explicit() {
        assert_eq!(Flags::parse::<&str>(&[]).unwrap().to_args(), ["-std=gnu17"]);
    }

    #[test]
    fn refuses_code_loading_and_output_flags() {
        for bad in [
            &["-fplugin=x.so"][..],
            &["-Xclang", "-load"],
            &["-o", "out"],
            &["-MF", "deps"],
            &["-include-pch", "x.pch"],
            &["--", "x"],
            &["-std=c++17"],
            &["-I", "-fplugin=x.so"],
            &["-I"],
            &["-std=c11", "-std=c17"],
            &["-isysroot", "/"],
        ] {
            assert!(Flags::parse(bad).is_err(), "{bad:?} was admitted");
        }
    }

    #[test]
    fn then_appends_and_lets_the_extra_standard_win() {
        let db = Flags::parse(&["-Iinc", "-std=c99"]).unwrap();
        let cli = Flags::parse(&["-isystem", "s"]).unwrap();
        assert_eq!(
            db.then(&cli).to_args(),
            ["-std=c99", "-I", "inc", "-isystem", "s"]
        );
        let cli_std = Flags::parse(&["-std=c11"]).unwrap();
        assert_eq!(db.then(&cli_std).std(), "c11");
    }

    #[test]
    fn filters_a_compile_command() {
        let args: Vec<String> = shell_split(
            "/usr/bin/cc -O2 -Wall -DFEATURE=1 -I../include -isystem /opt/sys -include ../cfg.h \
             -std=c99 -fPIC -fplugin=evil.so -Xclang -load -Xclang evil.so -MF deps.d -o main.o -c ../src/main.c",
        )
        .unwrap();
        let f = from_compile_command(&args, Path::new("/proj/build"), Path::new("/proj"));
        assert_eq!(
            f.flags.to_args(),
            [
                "-std=c99",
                "-D",
                "FEATURE=1",
                "-I",
                "include",
                "-isystem",
                "/opt/sys",
                "-include",
                "cfg.h"
            ]
        );
        assert_eq!(
            f.dropped,
            ["-MF", "-O2", "-Wall", "-Xclang", "-c", "-fPIC", "-fplugin", "-o"]
        );
    }

    #[test]
    fn rebases_the_root_itself() {
        let f = from_compile_command(
            &["cc".into(), "-I.".into()],
            Path::new("/proj"),
            Path::new("/proj"),
        );
        assert_eq!(f.flags.to_args()[1..], ["-I", "."]);
    }

    #[test]
    fn splits_like_a_shell() {
        assert_eq!(
            shell_split(r#"cc -DNAME="\"x y\"" 'a b' c\ d"#).unwrap(),
            ["cc", r#"-DNAME="x y""#, "a b", "c d"]
        );
        assert!(shell_split("cc 'open").is_err());
    }
}
