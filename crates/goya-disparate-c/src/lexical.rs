//! A lexical pass over C source for what the AST does not keep:
//! preprocessor directives. `#include`, `#define` and conditionals are gone
//! by the time clang builds its AST, and code in an inactive branch is not
//! in it at all, so they are read from the text.
//!
//! This is not a preprocessor. It evaluates nothing, and it reports every
//! directive, active or not, at its source position.

/// One preprocessor directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// Byte offset of the `#`.
    pub start: usize,
    /// Byte offset just past the directive's last character, before the newline.
    pub end: usize,
    /// Directive name (`include`, `define`, `if`, ...). Empty for a null directive.
    pub name: String,
    /// The rest of the logical line: continuations joined, comments removed,
    /// whitespace collapsed.
    pub body: String,
}

/// Returns `text` with comments replaced by spaces. Newlines inside block
/// comments are kept, so offsets and line numbers are unchanged. String and
/// character literals are skipped, so `"/*"` is not a comment.
pub fn blank_comments(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                let quote = b[i];
                i += 1;
                while i < b.len() && b[i] != quote && b[i] != b'\n' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                // A line comment runs to an unescaped newline.
                while i < b.len() && b[i] != b'\n' {
                    if b[i] == b'\\' && b.get(i + 1) == Some(&b'\n') {
                        out[i] = b' ';
                        i += 2;
                        continue;
                    }
                    out[i] = b' ';
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                out[i] = b' ';
                out[i + 1] = b' ';
                i += 2;
                while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                    if b[i] != b'\n' {
                        out[i] = b' ';
                    }
                    i += 1;
                }
                if i < b.len() {
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                }
            }
            _ => i += 1,
        }
    }
    // Each blanked byte becomes an ASCII space, so a multi-byte character
    // inside a comment becomes several spaces: still valid UTF-8, same length.
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// Every directive in `text`, in source order.
pub fn directives(text: &str) -> Vec<Directive> {
    let code = blank_comments(text);
    let b = code.as_bytes();
    let mut out = Vec::new();
    let mut line_start = 0;
    while line_start < b.len() {
        // The logical line: physical lines joined by backslash-newline.
        let mut end = line_start;
        loop {
            while end < b.len() && b[end] != b'\n' {
                end += 1;
            }
            let continued = end > line_start && b[end - 1] == b'\\'
                || end > line_start + 1 && b[end - 1] == b'\r' && b[end - 2] == b'\\';
            if continued && end < b.len() {
                end += 1;
                continue;
            }
            break;
        }
        let logical = &code[line_start..end];
        let trimmed = logical.trim_start_matches([' ', '\t', '\x0c', '\x0b']);
        if let Some(after_hash) = trimmed.strip_prefix('#') {
            let start = line_start + (logical.len() - trimmed.len());
            let joined = after_hash.replace("\\\r\n", " ").replace("\\\n", " ");
            let rest = joined.trim_start();
            let name_len = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let name = rest[..name_len].to_string();
            let body = rest[name_len..]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let mut stop = end;
            while stop > start && matches!(b[stop - 1], b'\r' | b' ' | b'\t') {
                stop -= 1;
            }
            out.push(Directive {
                start,
                end: stop,
                name,
                body,
            });
        }
        line_start = end + 1;
    }
    out
}

/// An `#include` target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludeTarget {
    pub header: String,
    /// `quote` for `"x.h"`, `angle` for `<x.h>`, `computed` for a macro.
    pub form: &'static str,
}

/// Reads the target of an `#include` (or `#include_next`) body.
pub fn include_target(body: &str) -> IncludeTarget {
    let body = body.trim();
    let quoted = |open: char, close: char| {
        body.strip_prefix(open)
            .and_then(|r| r.find(close).map(|end| r[..end].to_string()))
    };
    if let Some(h) = quoted('"', '"') {
        IncludeTarget {
            header: h,
            form: "quote",
        }
    } else if let Some(h) = quoted('<', '>') {
        IncludeTarget {
            header: h,
            form: "angle",
        }
    } else {
        IncludeTarget {
            header: body.to_string(),
            form: "computed",
        }
    }
}

/// A `#define`: name, parameters for a function-like macro, replacement text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Define {
    pub name: String,
    pub params: Option<Vec<String>>,
    pub replacement: String,
}

/// Parses the text after `define` (see [`raw_after_name`]). A macro is
/// function-like only when `(` follows the name with no space between.
pub fn define(raw_after_define: &str) -> Option<Define> {
    let raw = raw_after_define.trim_start();
    let name_len = raw
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(raw.len());
    if name_len == 0 {
        return None;
    }
    let name = raw[..name_len].to_string();
    let rest = &raw[name_len..];
    let (params, replacement) = match rest.strip_prefix('(') {
        Some(r) => {
            let close = r.find(')')?;
            let params = r[..close]
                .split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect();
            (Some(params), &r[close + 1..])
        }
        None => (None, rest),
    };
    let replacement = replacement.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(Define {
        name,
        params,
        replacement,
    })
}

/// The text of a directive after its name, comments blanked and
/// continuations joined but spacing kept, so `#define F(x)` and
/// `#define F (x)` stay distinct.
pub fn raw_after_name(text: &str, d: &Directive) -> String {
    let code = blank_comments(text);
    let seg = code[d.start..d.end]
        .replace("\\\r\n", " ")
        .replace("\\\n", " ");
    let after_hash = seg.trim_start().trim_start_matches('#').trim_start();
    after_hash[d.name.len().min(after_hash.len())..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_blank_without_moving_offsets() {
        let t = "a /* x\ny */ b // c\n\"/*\" d";
        let c = blank_comments(t);
        assert_eq!(c.len(), t.len());
        assert_eq!(c, "a     \n     b     \n\"/*\" d");
    }

    #[test]
    fn finds_directives_with_continuations_and_comments() {
        let t = "#include <a.h>\n  # define X \\\n   1 /* one */\nint x;\n/* #include \"no.h\" */\n#if X\n#endif\n";
        let d = directives(t);
        let names: Vec<_> = d
            .iter()
            .map(|d| (d.name.as_str(), d.body.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("include", "<a.h>"),
                ("define", "X 1"),
                ("if", "X"),
                ("endif", "")
            ]
        );
        assert_eq!(&t[d[1].start..d[1].start + 1], "#");
        assert_eq!(&t[d[0].start..d[0].end], "#include <a.h>");
    }

    #[test]
    fn include_forms() {
        assert_eq!(include_target("\"a/b.h\"").form, "quote");
        assert_eq!(
            include_target("<raylib.h>"),
            IncludeTarget {
                header: "raylib.h".into(),
                form: "angle"
            }
        );
        assert_eq!(include_target("HEADER").form, "computed");
    }

    #[test]
    fn object_and_function_like_defines() {
        let t = "#define SQ(a) ((a) * (a))\n#define N (3)\n";
        let d = directives(t);
        let sq = define(&raw_after_name(t, &d[0])).unwrap();
        assert_eq!(sq.params.as_deref(), Some(&["a".to_string()][..]));
        assert_eq!(sq.replacement, "((a) * (a))");
        let n = define(&raw_after_name(t, &d[1])).unwrap();
        assert_eq!((n.params, n.replacement.as_str()), (None, "(3)"));
    }
}
