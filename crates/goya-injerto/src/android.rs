//! Conservative binary Android XML and DEX inventory readers.
use crate::Result;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

fn range(b: &[u8], p: usize, n: usize) -> Result<&[u8]> {
    b.get(p..p.checked_add(n).ok_or("offset overflow")?)
        .ok_or_else(|| "truncated binary data".into())
}
fn u16le(b: &[u8], p: usize) -> Result<usize> {
    let v = range(b, p, 2)?;
    Ok(u16::from_le_bytes([v[0], v[1]]) as usize)
}
fn u32le(b: &[u8], p: usize) -> Result<usize> {
    let v = range(b, p, 4)?;
    Ok(u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as usize)
}
fn chunk(b: &[u8]) -> Result<(usize, usize, usize)> {
    let t = u16le(b, 0)?;
    let h = u16le(b, 2)?;
    let n = u32le(b, 4)?;
    if h < 8 || n < h || n > b.len() {
        return Err("invalid chunk bounds".into());
    }
    Ok((t, h, n))
}
fn len8(b: &[u8], p: &mut usize) -> Result<usize> {
    let a = range(b, *p, 1)?[0] as usize;
    *p += 1;
    if a & 128 != 0 {
        let c = range(b, *p, 1)?[0] as usize;
        *p += 1;
        Ok(((a & 127) << 8) | c)
    } else {
        Ok(a)
    }
}
fn len16(b: &[u8], p: &mut usize) -> Result<usize> {
    let a = u16le(b, *p)?;
    *p += 2;
    if a & 0x8000 != 0 {
        let c = u16le(b, *p)?;
        *p += 2;
        Ok(((a & 0x7fff) << 16) | c)
    } else {
        Ok(a)
    }
}
fn strings(b: &[u8]) -> Result<Vec<String>> {
    let (_, h, n) = chunk(b)?;
    if h < 28 {
        return Err("short string pool".into());
    }
    let count = u32le(b, 8)?;
    let styles = u32le(b, 12)?;
    let flags = u32le(b, 16)?;
    let start = u32le(b, 20)?;
    let style_start = u32le(b, 24)?;
    let table_end = h
        .checked_add(
            count
                .checked_add(styles)
                .and_then(|v| v.checked_mul(4))
                .ok_or("pool overflow")?,
        )
        .ok_or("pool overflow")?;
    if count > 100000 || table_end > start || start > n {
        return Err("string pool budget or bounds".into());
    }
    let end = if style_start == 0 { n } else { style_start };
    if end < start || end > n {
        return Err("string pool bounds".into());
    }
    let mut out = Vec::new();
    let mut decoded = 0usize;
    for i in 0..count {
        let offset = u32le(b, h + i * 4)?;
        let mut p = start.checked_add(offset).ok_or("string offset overflow")?;
        let text = if flags & 0x100 != 0 {
            let units = len8(&b[..end], &mut p)?;
            let bytes = len8(&b[..end], &mut p)?;
            let s = std::str::from_utf8(range(&b[..end], p, bytes)?)
                .map_err(|_| "invalid UTF8 pool")?;
            if s.encode_utf16().count() != units || range(&b[..end], p + bytes, 1)?[0] != 0 {
                return Err("string length or terminator".into());
            }
            s.to_string()
        } else {
            let units = len16(&b[..end], &mut p)?;
            let raw = range(&b[..end], p, units.checked_mul(2).ok_or("string overflow")?)?;
            if u16le(&b[..end], p + raw.len())? != 0 {
                return Err("UTF16 terminator".into());
            }
            let v: Vec<_> = raw
                .chunks_exact(2)
                .map(|s| u16::from_le_bytes([s[0], s[1]]))
                .collect();
            String::from_utf16(&v).map_err(|_| "invalid UTF16 pool")?
        };
        decoded = decoded.checked_add(text.len()).ok_or("pool budget")?;
        if decoded > 16 * 1024 * 1024 {
            return Err("decoded string pool budget".into());
        }
        out.push(text);
    }
    Ok(out)
}
fn string(pool: &[String], index: usize) -> Result<String> {
    pool.get(index)
        .cloned()
        .ok_or_else(|| "invalid string index".into())
}

#[derive(Clone, Debug, Serialize)]
pub struct Attribute {
    pub namespace: Option<String>,
    pub name: String,
    pub value: String,
    pub value_type: u8,
    pub data: u32,
}
#[derive(Clone, Debug, Serialize)]
pub struct Element {
    pub name: String,
    pub namespace: Option<String>,
    pub byte_offset: usize,
    pub depth: usize,
    pub attributes: Vec<Attribute>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Manifest {
    pub package: String,
    pub split: Option<String>,
    pub version_code: Option<String>,
    pub version_code_major: Option<String>,
    pub permissions: BTreeSet<String>,
    pub uses_splits: BTreeSet<String>,
    pub elements: Vec<Element>,
}
const ANDROID: &str = "http://schemas.android.com/apk/res/android";
fn attr(e: &Element, ns: Option<&str>, name: &str) -> Option<String> {
    e.attributes
        .iter()
        .find(|a| a.name == name && a.namespace.as_deref() == ns)
        .map(|a| a.value.clone())
}
pub struct BinaryXml {
    pub elements: Vec<Element>,
    pub has_cdata: bool,
}

/// Decode the shared Android compiled XML container without inferring resource values.
pub fn binary_xml(b: &[u8]) -> Result<BinaryXml> {
    let (t, h, n) = chunk(b)?;
    if t != 3 || n != b.len() {
        return Err("expected compiled Android binary XML".into());
    }
    let mut p = h;
    let mut pool = None;
    let mut elements = Vec::new();
    let mut stack = Vec::new();
    let mut roots = 0;
    let mut decoded_budget = 0usize;
    let mut has_cdata = false;
    while p < n {
        let (t, h, len) = chunk(&b[p..n])?;
        let c = &b[p..p + len];
        match t {
            1 => {
                if pool.is_some() {
                    return Err("duplicate string pool".into());
                }
                pool = Some(strings(c)?);
            }
            0x102 => {
                if h != 16 || len < 36 {
                    return Err("short XML element".into());
                }
                let pool = pool.as_ref().ok_or("missing string pool")?;
                let name = string(pool, u32le(c, 20)?)?;
                let ns = u32le(c, 16)?;
                let namespace = if ns == 0xffffffff {
                    None
                } else {
                    Some(string(pool, ns)?)
                };
                decoded_budget += name.len() + namespace.as_ref().map_or(0, String::len);
                if decoded_budget > 16 * 1024 * 1024 {
                    return Err("XML decoded byte budget".into());
                }
                let start = u16le(c, 24)?;
                let size = u16le(c, 26)?;
                let count = u16le(c, 28)?;
                if start < 20
                    || size < 20
                    || count > 4096
                    || stack.len() >= 128
                    || elements.len() >= 20000
                {
                    return Err("XML bounds or budget".into());
                }
                range(
                    c,
                    16 + start,
                    count.checked_mul(size).ok_or("attribute overflow")?,
                )?;
                let mut attributes = Vec::new();
                let mut seen = BTreeSet::new();
                for i in 0..count {
                    let a = 16 + start + i * size;
                    let ns = u32le(c, a)?;
                    let namespace = if ns == 0xffffffff {
                        None
                    } else {
                        Some(string(pool, ns)?)
                    };
                    let name = string(pool, u32le(c, a + 4)?)?;
                    if !seen.insert((namespace.clone(), name.clone())) {
                        return Err("duplicate XML attribute".into());
                    }
                    let raw = u32le(c, a + 8)?;
                    let value_type = range(c, a + 15, 1)?[0];
                    let data = u32le(c, a + 16)? as u32;
                    if u16le(c, a + 12)? != 8 {
                        return Err("invalid typed value".into());
                    }
                    // Identity uses the typed value. Raw lexical data is not an alternate authority.
                    let value = match value_type {
                        3 => string(pool, data as usize)?,
                        0x10 => data.to_string(),
                        0x11 => data.to_string(),
                        0x12 => (data != 0).to_string(),
                        _ if raw != 0xffffffff => string(pool, raw)?,
                        _ => format!("type:{value_type:02x}:0x{data:08x}"),
                    };
                    decoded_budget +=
                        name.len() + namespace.as_ref().map_or(0, String::len) + value.len();
                    if decoded_budget > 16 * 1024 * 1024 {
                        return Err("XML decoded byte budget".into());
                    }
                    attributes.push(Attribute {
                        namespace,
                        name,
                        value,
                        value_type,
                        data,
                    });
                }
                if stack.is_empty() {
                    roots += 1;
                }
                elements.push(Element {
                    name: name.clone(),
                    namespace: namespace.clone(),
                    byte_offset: p,
                    depth: stack.len(),
                    attributes,
                });
                stack.push((namespace, name));
            }
            0x103 => {
                if h != 16 || len < 24 {
                    return Err("short XML end element".into());
                }
                let name = string(pool.as_ref().ok_or("missing pool")?, u32le(c, 20)?)?;
                let ns = u32le(c, 16)?;
                let namespace = if ns == 0xffffffff {
                    None
                } else {
                    Some(string(pool.as_ref().ok_or("missing pool")?, ns)?)
                };
                if stack.pop() != Some((namespace, name)) {
                    return Err("mismatched XML element".into());
                }
            }
            0x104 => {
                has_cdata = true;
            }
            0x100 | 0x101 | 0x180 => {} // namespace declarations and resource maps: raw bytes retained
            _ => return Err(format!("unsupported XML chunk {t:#x}")),
        }
        p += len;
    }
    if roots != 1 || !stack.is_empty() {
        return Err("invalid XML root".into());
    }
    Ok(BinaryXml {
        elements,
        has_cdata,
    })
}

pub fn manifest(b: &[u8]) -> Result<Manifest> {
    let elements = binary_xml(b)?.elements;
    if elements
        .first()
        .is_none_or(|e| e.name != "manifest" || e.namespace.is_some())
    {
        return Err("invalid manifest root".into());
    }
    let root = &elements[0];
    let package = attr(root, None, "package").ok_or("missing manifest package")?;
    if package.is_empty() || package.starts_with("type:") {
        return Err("unresolved manifest identity".into());
    }
    let split = attr(root, None, "split").filter(|s| !s.is_empty());
    let version_code = attr(root, Some(ANDROID), "versionCode");
    let version_code_major = attr(root, Some(ANDROID), "versionCodeMajor");
    let mut permissions = BTreeSet::new();
    let mut uses_splits = BTreeSet::new();
    for e in &elements {
        if e.depth == 1
            && matches!(
                e.name.as_str(),
                "uses-permission" | "uses-permission-sdk-23" | "uses-permission-sdk-m"
            )
        {
            if let Some(v) = attr(e, Some(ANDROID), "name") {
                permissions.insert(v);
            }
        }
        if e.depth == 1 && e.name == "uses-split" {
            if let Some(v) = attr(e, Some(ANDROID), "name") {
                uses_splits.insert(v);
            }
        }
    }
    Ok(Manifest {
        package,
        split,
        version_code,
        version_code_major,
        permissions,
        uses_splits,
        elements,
    })
}

#[derive(Debug, Serialize)]
pub struct Dex {
    pub version: String,
    pub strings: usize,
    pub methods: usize,
    pub fields: usize,
    pub defined_types: BTreeSet<String>,
    pub referenced_types: BTreeSet<String>,
    pub validation: &'static str,
}
fn table(b: &[u8], at: usize, width: usize) -> Result<(usize, usize)> {
    let count = u32le(b, at)?;
    let off = u32le(b, at + 4)?;
    if count > 1000000 || (count == 0) != (off == 0) || (count > 0 && off < 112) {
        return Err("invalid DEX table".into());
    }
    range(
        b,
        off,
        count.checked_mul(width).ok_or("DEX table overflow")?,
    )?;
    Ok((count, off))
}
fn uleb(b: &[u8], p: &mut usize) -> Result<usize> {
    let mut value = 0usize;
    for i in 0..5 {
        let c = range(b, *p, 1)?[0];
        *p += 1;
        if i == 4 && c > 15 {
            return Err("ULEB128 overflow".into());
        }
        value |= ((c & 127) as usize) << (i * 7);
        if c & 128 == 0 {
            return Ok(value);
        }
    }
    Err("unterminated ULEB128".into())
}
fn mutf(b: &[u8], offset: usize) -> Result<String> {
    let mut p = offset;
    let units = uleb(b, &mut p)?;
    if units > 65536 {
        return Err("DEX descriptor length budget".into());
    }
    let mut out = Vec::new();
    while range(b, p, 1)?[0] != 0 {
        let a = range(b, p, 1)?[0];
        p += 1;
        let (n, mut v) = if a < 128 {
            (0, a as u16)
        } else if a & 0xe0 == 0xc0 {
            (1, (a & 31) as u16)
        } else if a & 0xf0 == 0xe0 {
            (2, (a & 15) as u16)
        } else {
            return Err("invalid MUTF8".into());
        };
        for _ in 0..n {
            let c = range(b, p, 1)?[0];
            p += 1;
            if c & 0xc0 != 0x80 {
                return Err("invalid MUTF8 continuation".into());
            }
            v = (v << 6) | (c & 63) as u16;
        }
        if (n == 1 && v < 128 && v != 0) || (n == 2 && v < 2048) {
            return Err("overlong MUTF8".into());
        }
        out.push(v);
        if out.len() > units {
            return Err("MUTF8 length mismatch".into());
        }
    }
    if out.len() != units {
        return Err("MUTF8 length mismatch".into());
    }
    String::from_utf16(&out).map_err(|_| "non-Unicode DEX descriptor".into())
}
pub fn dex(b: &[u8]) -> Result<Dex> {
    if range(b, 0, 4)? != b"dex\n" || range(b, 7, 1)? != [0] {
        return Err("invalid DEX magic".into());
    }
    let version = std::str::from_utf8(range(b, 4, 3)?).map_err(|_| "invalid DEX version")?;
    if !matches!(version, "035" | "037" | "038" | "039" | "040") {
        return Err("unsupported DEX version (containers/compact DEX deferred)".into());
    }
    if u32le(b, 32)? != b.len() || u32le(b, 36)? != 112 || u32le(b, 40)? != 0x12345678 {
        return Err("DEX size/header/endian mismatch".into());
    }
    let (strings, so) = table(b, 56, 4)?;
    let (types, to) = table(b, 64, 4)?;
    table(b, 72, 12)?;
    let (fields, _) = table(b, 80, 8)?;
    let (methods, _) = table(b, 88, 8)?;
    let (classes, co) = table(b, 96, 32)?;
    let mut names = Vec::new();
    let mut cached = BTreeMap::new();
    let mut total = 0usize;
    for i in 0..types {
        let index = u32le(b, to + i * 4)?;
        if index >= strings {
            return Err("DEX type string index".into());
        }
        let off = u32le(b, so + index * 4)?;
        let name = if let Some(s) = cached.get(&off) {
            String::clone(s)
        } else {
            let s = mutf(b, off)?;
            cached.insert(off, s.clone());
            s
        };
        total += name.len();
        if total > 16 * 1024 * 1024 {
            return Err("DEX type inventory budget".into());
        }
        names.push(name);
    }
    let mut defined_types = BTreeSet::new();
    for i in 0..classes {
        let index = u32le(b, co + i * 32)?;
        let name = names.get(index).ok_or("DEX class index")?;
        if !defined_types.insert(name.clone()) {
            return Err("duplicate DEX class definition".into());
        }
    }
    Ok(Dex {
        version: version.into(),
        strings,
        methods,
        fields,
        defined_types,
        referenced_types: names.into_iter().collect(),
        validation: "header_and_type_inventory_only",
    })
}
