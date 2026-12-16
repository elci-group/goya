//! Independent readers for the formats Paella checks. They share no code
//! with OpenOrbis or LibOrbisPkg, so a bug in the producing tool is not also
//! a bug in the check. Layouts were confirmed against the unmodified
//! OpenOrbis v0.5.4 hello_world package (docs/VERIFICATION.md).

use crate::util::sha256_raw;
use std::collections::BTreeMap;

fn be32(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4)
        .map(|s| u32::from_be_bytes(s.try_into().unwrap()))
}
fn be64(b: &[u8], o: usize) -> Option<u64> {
    b.get(o..o + 8)
        .map(|s| u64::from_be_bytes(s.try_into().unwrap()))
}
fn le16(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2)
        .map(|s| u16::from_le_bytes(s.try_into().unwrap()))
}
fn le32(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
}
fn le64(b: &[u8], o: usize) -> Option<u64> {
    b.get(o..o + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap()))
}

fn range(len: usize, off: u64, size: u64) -> Option<std::ops::Range<usize>> {
    let end = off.checked_add(size)?;
    if end > len as u64 {
        return None;
    }
    Some(off as usize..end as usize)
}

// ---------------------------------------------------------------- SFO ---

#[derive(Debug, Clone, PartialEq)]
pub enum SfoValue {
    Int(u32),
    Text(String),
    Bytes(Vec<u8>),
}

/// Parse a `param.sfo` (little-endian `\0PSF` table).
pub fn parse_sfo(b: &[u8]) -> Result<BTreeMap<String, SfoValue>, String> {
    if b.len() < 20 || &b[..4] != b"\0PSF" {
        return Err("not an SFO (missing \\0PSF magic)".into());
    }
    let version = le32(b, 4).unwrap();
    if version != 0x101 {
        return Err(format!("SFO version {version:#x}, expected 0x101"));
    }
    let keys = le32(b, 8).unwrap() as usize;
    let data = le32(b, 12).unwrap() as usize;
    let n = le32(b, 16).unwrap() as usize;
    if n > 256 || 20 + n * 16 > b.len() || keys > b.len() || data > b.len() || keys < 20 + n * 16 {
        return Err(format!(
            "SFO table out of bounds (entries {n}, keys {keys:#x}, data {data:#x}, size {:#x})",
            b.len()
        ));
    }
    let mut out = BTreeMap::new();
    for i in 0..n {
        let e = 20 + i * 16;
        let koff = keys + le16(b, e).unwrap() as usize;
        let fmt = le16(b, e + 2).unwrap();
        let len = le32(b, e + 4).unwrap() as usize;
        let max = le32(b, e + 8).unwrap() as usize;
        let doff = data + le32(b, e + 12).unwrap() as usize;
        if len > max || doff.checked_add(max).is_none_or(|end| end > b.len()) || koff >= b.len() {
            return Err(format!("SFO entry {i} out of bounds"));
        }
        let kend = b[koff..]
            .iter()
            .position(|&c| c == 0)
            .ok_or(format!("SFO entry {i} key unterminated"))?;
        let key = std::str::from_utf8(&b[koff..koff + kend])
            .map_err(|_| format!("SFO entry {i} key not UTF-8"))?
            .to_string();
        let raw = &b[doff..doff + len];
        let value = match fmt {
            0x0404 if len == 4 => SfoValue::Int(u32::from_le_bytes(raw.try_into().unwrap())),
            0x0204 => {
                let t = raw.strip_suffix(&[0]).unwrap_or(raw);
                SfoValue::Text(
                    std::str::from_utf8(t)
                        .map_err(|_| format!("SFO {key} not UTF-8"))?
                        .to_string(),
                )
            }
            _ => SfoValue::Bytes(raw.to_vec()),
        };
        if out.insert(key.clone(), value).is_some() {
            return Err(format!("SFO key {key} appears twice"));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- PKG ---

pub const ENTRY_DIGESTS: u32 = 0x0001;
pub const ENTRY_PARAM_SFO: u32 = 0x1000;
pub const ENTRY_ICON0_PNG: u32 = 0x1200;
const PKG_MAGIC: u32 = 0x7F43_4E54; // "\x7FCNT"

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PkgEntry {
    pub id: u32,
    pub flags1: u32,
    pub flags2: u32,
    pub offset: u32,
    pub size: u32,
    pub digest_ok: Option<bool>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PkgReport {
    pub size: u64,
    pub content_id: String,
    pub entries: Vec<PkgEntry>,
    pub checks: Vec<(String, bool, String)>,
    #[serde(skip)]
    pub sfo: BTreeMap<String, SfoValue>,
    #[serde(skip)]
    pub icon: Vec<u8>,
}

impl PkgReport {
    pub fn failures(&self) -> Vec<String> {
        self.checks
            .iter()
            .filter(|c| !c.1)
            .map(|c| format!("{}: {}", c.0, c.2))
            .collect()
    }
}

/// Read a PKG and recompute every digest that does not need console keys:
/// header, digest table, body, outer PFS image, PFS signed region, and each
/// entry against the DIGESTS table. Returns `Err` only when the container is
/// too malformed to inspect.
pub fn read_pkg(b: &[u8]) -> Result<PkgReport, String> {
    if b.len() < 0x1000 {
        return Err(format!("{} bytes is smaller than a PKG header", b.len()));
    }
    if be32(b, 0).unwrap() != PKG_MAGIC {
        return Err(format!(
            "magic {:#010x}, expected {PKG_MAGIC:#010x} (\\x7FCNT)",
            be32(b, 0).unwrap()
        ));
    }
    let mut checks = Vec::new();
    let mut check =
        |name: &str, ok: bool, detail: String| checks.push((name.to_string(), ok, detail));
    let entry_count = be32(b, 0x10).unwrap() as usize;
    let table = be32(b, 0x18).unwrap() as u64;
    let body_off = be64(b, 0x20).unwrap();
    let body_size = be64(b, 0x28).unwrap();
    let cid_raw = &b[0x40..0x40 + 0x24];
    let content_id =
        String::from_utf8_lossy(cid_raw.split(|&c| c == 0).next().unwrap_or(&[])).into_owned();
    let pfs_off = be64(b, 0x410).unwrap();
    let pfs_size = be64(b, 0x418).unwrap();
    let pkg_size = be64(b, 0x430).unwrap();
    let signed_size = be32(b, 0x438).unwrap() as u64;
    check(
        "pkg_size field",
        pkg_size == b.len() as u64,
        format!("header says {pkg_size}, file is {}", b.len()),
    );
    check(
        "header digest @0xFE0",
        sha256_raw(&b[..0xFE0]) == b[0xFE0..0x1000],
        "SHA-256 of bytes 0..0xFE0".into(),
    );
    match range(b.len(), body_off, body_size) {
        Some(r) => check(
            "body digest @0x160",
            sha256_raw(&b[r]) == b[0x160..0x180],
            format!("body {body_off:#x}+{body_size:#x}"),
        ),
        None => check(
            "body range",
            false,
            format!("body {body_off:#x}+{body_size:#x} beyond file"),
        ),
    }
    match range(b.len(), pfs_off, pfs_size) {
        Some(r) => {
            check(
                "pfs image digest @0x440",
                sha256_raw(&b[r.clone()]) == b[0x440..0x460],
                format!("pfs {pfs_off:#x}+{pfs_size:#x}"),
            );
            match range(b.len(), pfs_off, signed_size) {
                Some(s) if signed_size > 0 => check(
                    "pfs signed digest @0x460",
                    sha256_raw(&b[s]) == b[0x460..0x480],
                    format!("first {signed_size:#x} bytes of the pfs"),
                ),
                _ => check(
                    "pfs signed range",
                    false,
                    format!("signed size {signed_size:#x}"),
                ),
            }
        }
        None => check(
            "pfs range",
            false,
            format!("pfs {pfs_off:#x}+{pfs_size:#x} beyond file"),
        ),
    }
    if entry_count == 0 || entry_count > 4096 {
        return Err(format!("entry count {entry_count} out of range"));
    }
    let tsize = entry_count as u64 * 32;
    let tr = range(b.len(), table, tsize)
        .ok_or(format!("entry table {table:#x}+{tsize:#x} beyond file"))?;
    let mut entries = Vec::with_capacity(entry_count);
    for i in 0..entry_count {
        let o = tr.start + i * 32;
        entries.push(PkgEntry {
            id: be32(b, o).unwrap(),
            flags1: be32(b, o + 8).unwrap(),
            flags2: be32(b, o + 12).unwrap(),
            offset: be32(b, o + 16).unwrap(),
            size: be32(b, o + 20).unwrap(),
            digest_ok: None,
        });
    }
    let digests = entries.iter().find(|e| e.id == ENTRY_DIGESTS).cloned();
    match &digests {
        None => check("DIGESTS entry", false, "absent".into()),
        Some(d) => match range(b.len(), u64::from(d.offset), u64::from(d.size)) {
            None => check("DIGESTS entry", false, "beyond file".into()),
            Some(dr) => {
                check(
                    "digest table hash @0x140",
                    sha256_raw(&b[dr.clone()]) == b[0x140..0x160],
                    "SHA-256 of the DIGESTS entry".into(),
                );
                if (d.size as usize) < entry_count * 32 {
                    check(
                        "DIGESTS size",
                        false,
                        format!("{} bytes for {entry_count} entries", d.size),
                    );
                }
                for (i, e) in entries.iter_mut().enumerate() {
                    if e.id == ENTRY_DIGESTS {
                        continue;
                    }
                    let want = b.get(dr.start + i * 32..dr.start + i * 32 + 32);
                    let ok = match (range(b.len(), u64::from(e.offset), u64::from(e.size)), want) {
                        (Some(r), Some(w)) => sha256_raw(&b[r]) == w,
                        _ => false,
                    };
                    e.digest_ok = Some(ok);
                }
                let bad: Vec<String> = entries
                    .iter()
                    .filter(|e| e.digest_ok == Some(false))
                    .map(|e| format!("{:#06x}", e.id))
                    .collect();
                check(
                    "entry digests",
                    bad.is_empty(),
                    if bad.is_empty() {
                        format!("{} entries", entry_count - 1)
                    } else {
                        format!("mismatch: {}", bad.join(", "))
                    },
                );
            }
        },
    }
    let get = |id: u32| -> Option<Vec<u8>> {
        let e = entries.iter().find(|e| e.id == id)?;
        range(b.len(), u64::from(e.offset), u64::from(e.size)).map(|r| b[r].to_vec())
    };
    let sfo = match get(ENTRY_PARAM_SFO) {
        None => {
            check("PARAM_SFO entry", false, "absent".into());
            BTreeMap::new()
        }
        Some(raw) => match parse_sfo(&raw) {
            Ok(s) => s,
            Err(e) => {
                check("PARAM_SFO parse", false, e);
                BTreeMap::new()
            }
        },
    };
    let icon = get(ENTRY_ICON0_PNG).unwrap_or_default();
    Ok(PkgReport {
        size: b.len() as u64,
        content_id,
        entries,
        checks,
        sfo,
        icon,
    })
}

// ---------------------------------------------------------- ELF, SELF ---

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfInfo {
    pub class64: bool,
    pub machine: u16,
    pub etype: u16,
    pub osabi: u8,
    pub interp: Option<String>,
    pub needed: Vec<String>,
}

/// Minimal ELF64 little-endian reader: header, PT_INTERP and DT_NEEDED.
pub fn read_elf(b: &[u8]) -> Result<ElfInfo, String> {
    if b.len() < 64 || &b[..4] != b"\x7fELF" {
        return Err("not an ELF file".into());
    }
    if b[4] != 2 || b[5] != 1 {
        return Err("not ELF64 little-endian".into());
    }
    let etype = le16(b, 16).unwrap();
    let machine = le16(b, 18).unwrap();
    let phoff = le64(b, 32).unwrap() as usize;
    let phentsize = le16(b, 54).unwrap() as usize;
    let phnum = le16(b, 56).unwrap() as usize;
    let mut interp = None;
    let mut dynamic = None;
    let mut loads = Vec::new();
    if phnum > 0 {
        if phentsize < 56
            || phoff
                .checked_add(phnum * phentsize)
                .is_none_or(|e| e > b.len())
        {
            return Err("program headers out of bounds".into());
        }
        for i in 0..phnum {
            let o = phoff + i * phentsize;
            let ptype = le32(b, o).unwrap();
            let off = le64(b, o + 8).unwrap();
            let vaddr = le64(b, o + 16).unwrap();
            let filesz = le64(b, o + 32).unwrap();
            match ptype {
                1 => loads.push((vaddr, off, filesz)),
                2 => dynamic = Some((off, filesz)),
                3 => {
                    let r = range(b.len(), off, filesz).ok_or("PT_INTERP out of bounds")?;
                    interp = Some(
                        String::from_utf8_lossy(b[r].split(|&c| c == 0).next().unwrap_or(&[]))
                            .into_owned(),
                    );
                }
                _ => {}
            }
        }
    }
    let mut needed = Vec::new();
    if let Some((off, size)) = dynamic {
        let r = range(b.len(), off, size).ok_or("PT_DYNAMIC out of bounds")?;
        let mut strtab = None;
        let mut need_offs = Vec::new();
        for e in r.step_by(16) {
            let (Some(tag), Some(val)) = (le64(b, e), le64(b, e + 8)) else {
                break;
            };
            match tag {
                0 => break,
                1 => need_offs.push(val),
                5 => strtab = Some(val),
                _ => {}
            }
        }
        if let Some(st) = strtab {
            // DT_STRTAB is a virtual address: map it through PT_LOAD.
            let file_off = loads
                .iter()
                .find(|(va, _, sz)| st >= *va && st < va + sz)
                .map(|(va, off, _)| st - va + off);
            if let Some(base) = file_off {
                for n in need_offs {
                    let s = (base + n) as usize;
                    if let Some(rest) = b.get(s..) {
                        let end = rest
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(rest.len())
                            .min(256);
                        needed.push(String::from_utf8_lossy(&rest[..end]).into_owned());
                    }
                }
            } else if !need_offs.is_empty() {
                return Err("DT_STRTAB is outside every PT_LOAD".into());
            }
        }
    }
    Ok(ElfInfo {
        class64: true,
        machine,
        etype,
        osabi: b[7],
        interp,
        needed,
    })
}

pub const SELF_MAGIC: [u8; 4] = [0x4F, 0x15, 0x3D, 0x1D];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfInfo {
    pub file_size_field: u64,
    pub segments: u16,
    pub elf_type: u16,
    pub elf_machine: u16,
}

/// A signed-ELF (fake SELF) as create-fself writes it: 0x20-byte header,
/// 0x20-byte segment entries, then the embedded ELF header.
pub fn read_self(b: &[u8]) -> Result<SelfInfo, String> {
    if b.len() < 0x20 || b[..4] != SELF_MAGIC {
        return Err("not a SELF (missing 4F 15 3D 1D magic)".into());
    }
    if b[4] != 0 || b[5] != 1 || b[6] != 1 {
        return Err(format!(
            "SELF version/mode/endian {:#04x}/{:#04x}/{:#04x}, expected 00/01/01",
            b[4], b[5], b[6]
        ));
    }
    let file_size_field = le64(b, 0x10).unwrap();
    let segments = le16(b, 0x18).unwrap();
    if segments == 0 || segments > 64 {
        return Err(format!("{segments} SELF segments"));
    }
    let elf = 0x20 + usize::from(segments) * 0x20;
    let hdr = b
        .get(elf..elf + 64)
        .ok_or("SELF too short for its embedded ELF header")?;
    if &hdr[..4] != b"\x7fELF" || hdr[4] != 2 {
        return Err("SELF does not embed an ELF64 header after its segment table".into());
    }
    if file_size_field != b.len() as u64 {
        return Err(format!(
            "SELF file size field {file_size_field} differs from the file's {} bytes",
            b.len()
        ));
    }
    Ok(SelfInfo {
        file_size_field,
        segments,
        elf_type: le16(hdr, 16).unwrap(),
        elf_machine: le16(hdr, 18).unwrap(),
    })
}

// ---------------------------------------------------------------- PNG ---

/// Width and height from a PNG's IHDR, after checking the signature.
pub fn png_size(b: &[u8]) -> Result<(u32, u32), String> {
    if b.len() < 33 || &b[..8] != b"\x89PNG\r\n\x1a\n" || &b[12..16] != b"IHDR" {
        return Err("not a PNG (signature or IHDR missing)".into());
    }
    Ok((be32(b, 16).unwrap(), be32(b, 20).unwrap()))
}

// ---------------------------------------------------------------- GP4 ---

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gp4 {
    pub content_id: String,
    pub files: Vec<(String, String)>,
    /// Directories declared under `<rootdir>`, as slash-joined paths.
    pub dirs: Vec<String>,
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(tag[start..start + end].to_string())
}

/// The content ID and `<file targ_path orig_path>` list of a GP4 project.
/// A deliberately small reader: GP4 from create-gp4 is flat and attribute-only.
pub fn read_gp4(text: &str) -> Result<Gp4, String> {
    if !text.contains("<psproject") || !text.contains("fmt=\"gp4\"") {
        return Err("not a GP4 project".into());
    }
    let pkg = text
        .split("<package ")
        .nth(1)
        .ok_or("no <package> element")?;
    let pkg_tag = &pkg[..pkg.find("/>").ok_or("unterminated <package>")?];
    let content_id = attr(pkg_tag, "content_id").ok_or("no content_id")?;
    let mut files = Vec::new();
    for chunk in text.split("<file ").skip(1) {
        let tag = &chunk[..chunk.find("/>").ok_or("unterminated <file>")?];
        let t = attr(tag, "targ_path").ok_or("file without targ_path")?;
        let o = attr(tag, "orig_path").ok_or("file without orig_path")?;
        files.push((t, o));
    }
    // <rootdir> nesting: <dir targ_name="a"> ... </dir> or <dir targ_name="b" />.
    let mut dirs = Vec::new();
    if let Some(root) = text.split("<rootdir>").nth(1) {
        let root = &root[..root.find("</rootdir>").ok_or("unterminated <rootdir>")?];
        let mut stack: Vec<String> = Vec::new();
        let mut rest = root;
        loop {
            let open = rest.find("<dir ");
            let close = rest.find("</dir>");
            match (open, close) {
                (Some(o), c) if c.is_none_or(|c| o < c) => {
                    let after = &rest[o..];
                    let end = after.find('>').ok_or("unterminated <dir>")?;
                    let tag = &after[..end];
                    let name = attr(tag, "targ_name").ok_or("dir without targ_name")?;
                    let mut path = stack.clone();
                    path.push(name.clone());
                    dirs.push(path.join("/"));
                    if !tag.trim_end().ends_with('/') {
                        stack.push(name);
                    }
                    rest = &after[end + 1..];
                }
                (_, Some(c)) => {
                    stack.pop().ok_or("unbalanced </dir>")?;
                    rest = &rest[c + "</dir>".len()..];
                }
                (None, None) => break,
                _ => break,
            }
        }
        if !stack.is_empty() {
            return Err("unbalanced <dir>".into());
        }
    }
    Ok(Gp4 {
        content_id,
        files,
        dirs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sfo_bytes(entries: &[(&str, SfoValue)]) -> Vec<u8> {
        let mut keys = Vec::new();
        let mut data = Vec::new();
        let mut table = Vec::new();
        for (k, v) in entries {
            let koff = keys.len() as u16;
            keys.extend_from_slice(k.as_bytes());
            keys.push(0);
            let (fmt, raw, max) = match v {
                SfoValue::Int(n) => (0x0404u16, n.to_le_bytes().to_vec(), 4u32),
                SfoValue::Text(t) => {
                    let mut r = t.as_bytes().to_vec();
                    r.push(0);
                    let m = (r.len() as u32).next_multiple_of(4);
                    (0x0204u16, r, m)
                }
                SfoValue::Bytes(b) => (0x0004u16, b.clone(), b.len() as u32),
            };
            let doff = data.len() as u32;
            table.extend_from_slice(&koff.to_le_bytes());
            table.extend_from_slice(&fmt.to_le_bytes());
            table.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            table.extend_from_slice(&max.to_le_bytes());
            table.extend_from_slice(&doff.to_le_bytes());
            data.extend_from_slice(&raw);
            data.resize(doff as usize + max as usize, 0);
        }
        while keys.len() % 4 != 0 {
            keys.push(0);
        }
        let kstart = 20 + table.len();
        let dstart = kstart + keys.len();
        let mut out = b"\0PSF".to_vec();
        out.extend_from_slice(&0x101u32.to_le_bytes());
        out.extend_from_slice(&(kstart as u32).to_le_bytes());
        out.extend_from_slice(&(dstart as u32).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        out.extend(table);
        out.extend(keys);
        out.extend(data);
        out
    }

    #[test]
    fn sfo_roundtrip_and_rejections() {
        let b = sfo_bytes(&[
            ("APP_TYPE", SfoValue::Int(1)),
            ("TITLE_ID", SfoValue::Text("PAEL00001".into())),
        ]);
        let s = parse_sfo(&b).unwrap();
        assert_eq!(s["APP_TYPE"], SfoValue::Int(1));
        assert_eq!(s["TITLE_ID"], SfoValue::Text("PAEL00001".into()));
        assert!(parse_sfo(&b[..b.len() - 8]).is_err(), "truncated");
        let mut bad = b.clone();
        bad[0] = b'X';
        assert!(parse_sfo(&bad).is_err());
        let mut huge = b.clone();
        huge[16..20].copy_from_slice(&100_000u32.to_le_bytes());
        assert!(parse_sfo(&huge).is_err());
    }

    #[test]
    fn pkg_reader_refuses_forgeries() {
        assert!(read_pkg(b"this is not a package").is_err());
        let mut fake = vec![0u8; 0x2000];
        fake[..4].copy_from_slice(b"PK\x03\x04");
        assert!(read_pkg(&fake).is_err(), "a zip renamed .pkg");
        let mut hdr = vec![0u8; 0x2000];
        hdr[..4].copy_from_slice(&PKG_MAGIC.to_be_bytes());
        // magic alone, with every digest zero, must not pass
        match read_pkg(&hdr) {
            Err(_) => {}
            Ok(r) => assert!(!r.failures().is_empty()),
        }
    }

    #[test]
    fn self_reader() {
        assert!(read_self(b"\x7fELF not a self").is_err());
        let mut b = vec![0u8; 0x20 + 0x20 + 64];
        b[..4].copy_from_slice(&SELF_MAGIC);
        b[5] = 1;
        b[6] = 1;
        b[0x18] = 1;
        let len = b.len() as u64;
        b[0x10..0x18].copy_from_slice(&len.to_le_bytes());
        b[0x40..0x44].copy_from_slice(b"\x7fELF");
        b[0x44] = 2;
        b[0x50..0x52].copy_from_slice(&0xFE10u16.to_le_bytes());
        b[0x52..0x54].copy_from_slice(&62u16.to_le_bytes());
        let s = read_self(&b).unwrap();
        assert_eq!((s.segments, s.elf_type, s.elf_machine), (1, 0xFE10, 62));
        b.push(0);
        assert!(read_self(&b).is_err(), "size field must match");
    }

    #[test]
    fn gp4_reader() {
        let text = r#"<?xml version="1.0"?><psproject fmt="gp4" version="1000"><volume><package content_id="IV0000-PAEL00001_00-PAELLAMINIMAL000" passcode="0" /></volume><files img_no="0"><file targ_path="eboot.bin" orig_path="eboot.bin" /></files></psproject>"#;
        let g = read_gp4(text).unwrap();
        assert_eq!(g.content_id, "IV0000-PAEL00001_00-PAELLAMINIMAL000");
        assert_eq!(
            g.files,
            vec![("eboot.bin".to_string(), "eboot.bin".to_string())]
        );
        assert!(read_gp4("<html/>").is_err());
        let tree = r#"<psproject fmt="gp4"><package content_id="X" /><files></files><rootdir>
            <dir targ_name="sce_sys"><dir targ_name="about" /></dir><dir targ_name="sce_module" />
            <dir targ_name="assets"><dir targ_name="misc" /></dir></rootdir></psproject>"#;
        let g = read_gp4(tree).unwrap();
        assert_eq!(
            g.dirs,
            vec![
                "sce_sys",
                "sce_sys/about",
                "sce_module",
                "assets",
                "assets/misc"
            ]
        );
        assert!(read_gp4(&tree.replace("</rootdir>", "<dir targ_name=\"x\"></rootdir>")).is_err());
    }

    #[test]
    fn png_header() {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend_from_slice(&512u32.to_be_bytes());
        b.extend_from_slice(&512u32.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(png_size(&b).unwrap(), (512, 512));
        assert!(png_size(b"GIF89a").is_err());
    }
}
