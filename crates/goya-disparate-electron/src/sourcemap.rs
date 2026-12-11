//! Source-map v3 consumption (`--sourcemap` output beside a bundle). The
//! generated file stays the provenance of record — its spans are exact — and
//! a mapping records where that position came from: the original source and
//! line, in element semantics.
//!
//! Only what FAIR uses is decoded: the `mappings` field (base64 VLQ) and the
//! `sources`/`sourceRoot` pair. `sourcesContent` is not read; the original
//! files are outside the extracted tree, so nothing is bound to them.

use serde_json::Value;

/// One generated line's mappings, sorted by generated column:
/// `(generated column, source index, source line, source column)`.
#[derive(Default)]
pub struct SourceMap {
    lines: Vec<Vec<(u32, u32, u32, u32)>>,
    sources: Vec<String>,
}

impl SourceMap {
    /// Parses a source map from its JSON. `None` when it is not a v3 map
    /// with decodable mappings; the bundle then extracts unmapped.
    pub fn parse(json: &Value) -> Option<Self> {
        if json.get("version").and_then(Value::as_i64) != Some(3) {
            return None;
        }
        let mut sources = Vec::new();
        match json.get("sources").and_then(Value::as_array) {
            Some(items) => {
                let root = json.get("sourceRoot").and_then(Value::as_str).unwrap_or("");
                for source in items {
                    let name = source.as_str().unwrap_or("<unknown>").to_string();
                    sources.push(if root.is_empty() {
                        name
                    } else {
                        format!("{root}/{name}")
                    });
                }
            }
            None => return None,
        }
        let mappings = json.get("mappings").and_then(Value::as_str)?;
        let mut map = Self {
            lines: Vec::new(),
            sources,
        };
        let mut src_index = 0u32;
        let mut src_line = 0u32;
        let mut src_column = 0u32;
        for (line_index, line) in mappings.split(';').enumerate() {
            let mut generated_column = 0u32;
            let mut decoded = Vec::new();
            for segment in line.split(',').filter(|s| !s.is_empty()) {
                let fields = decode_vlq(segment);
                match fields.first() {
                    None => continue,
                    Some(gen_col) => {
                        generated_column = generated_column.wrapping_add(*gen_col);
                        if fields.len() >= 4 {
                            src_index = src_index.wrapping_add(fields[1]);
                            src_line = src_line.wrapping_add(fields[2]);
                            src_column = src_column.wrapping_add(fields[3]);
                            decoded.push((generated_column, src_index, src_line, src_column));
                        }
                    }
                }
            }
            decoded.sort_by_key(|(column, _, _, _)| *column);
            let _ = line_index;
            map.lines.push(decoded);
        }
        Some(map)
    }

    /// The original source and 0-based line behind a position in the
    /// generated file: the last mapping at or before the column on that
    /// line. 1-based line is the caller's business.
    pub fn original_at(&self, line: u32, column: u32) -> Option<(&str, u32)> {
        let line = self.lines.get(line as usize)?;
        let mut found: Option<(u32, u32, u32, u32)> = None;
        for segment in line {
            if segment.0 <= column {
                found = Some(*segment);
            } else {
                break;
            }
        }
        let (_, index, source_line, _) = found?;
        Some((self.sources.get(index as usize)?, source_line))
    }
}

/// Decodes one comma-free segment of base64 VLQ fields.
fn decode_vlq(segment: &str) -> Vec<u32> {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    fn digit(byte: u8) -> Option<u32> {
        CHARS.iter().position(|c| *c == byte).map(|p| p as u32)
    }
    let mut fields = Vec::new();
    let mut value = 0u32;
    let mut shift = 0u32;
    for byte in segment.bytes() {
        let Some(digit) = digit(byte) else {
            fields.clear();
            return fields;
        };
        let continuation = digit & 32 != 0;
        value += (digit & 31) << shift;
        if continuation {
            shift += 5;
        } else {
            let negative = value & 1 != 0;
            let magnitude = value >> 1;
            fields.push(if negative {
                magnitude.wrapping_neg()
            } else {
                magnitude
            });
            value = 0;
            shift = 0;
        }
    }
    if shift != 0 {
        fields.clear();
    }
    fields
}
