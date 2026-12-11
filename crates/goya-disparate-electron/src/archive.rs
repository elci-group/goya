//! Packed distribution targets (`electron-builder`'s `tar.gz` for Linux and
//! `zip` for Linux, Windows and macOS), read into memory under the same
//! budgets and refusal discipline as `app.asar`. Nothing is written to disk,
//! so archive paths can never escape a root, and every entry is checksummed
//! where the format carries one.
//!
//! The other P1 distribution shapes — AppImage (squashfs), Debian/RPM
//! packages, NSIS installers and macOS DMG — are not implemented and are
//! refused as unsupported input.

use crate::material::{Budgets, Inventory, Material, Skipped, Tally};
use crate::ExtractError;
use flate2::read::{DeflateDecoder, GzDecoder};
use std::io::Read;

/// Refuses an entry name that is not a clean relative `/`-separated path:
/// absolute, `..`, `.`-components, backslashes and NUL all escape or mangle
/// the root, and are errors, not skips — the same rule as ASAR names.
pub(crate) fn valid_entry_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Debian-family archives pack their trees under `./`, so entry names
/// arrive with a leading `./` (and a bare `./` for the root itself).
/// Stripping that is format-idiomatic; everything else is validated as-is.
fn clean_tar_name(name: &str) -> String {
    let mut name = name.trim_end_matches('/').to_string();
    while let Some(stripped) = name
        .strip_prefix("./")
        .or_else(|| name.strip_prefix('.').filter(|_| name == "."))
    {
        name = stripped.to_string();
    }
    name
}

fn skipped(path: String, observed: &'static str, reason: &'static str, detail: &str) -> Skipped {
    Skipped {
        path,
        observed,
        reason,
        detail: detail.into(),
    }
}

// ---- tar (ustar) -----------------------------------------------------------
//
// 512-byte headers: name (0..100), size (124..136, octal), typeflag (156),
// magic (257..263), prefix (345..500). Data follows in 512-byte blocks. GNU
// `L` long names and PAX `x` extended headers carry names too long for the
// header fields; both are supported, other metadata records are not read.

const BLOCK: usize = 512;

fn octal(field: &[u8]) -> Option<u64> {
    let text: String = field
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| *b as char)
        .collect();
    u64::from_str_radix(text.trim(), 8).ok()
}

fn field(bytes: &[u8], at: usize, len: usize) -> Option<&[u8]> {
    let field = bytes.get(at..at + len)?;
    let end = field.iter().position(|b| *b == 0).unwrap_or(len);
    Some(&field[..end])
}

fn text_field(bytes: &[u8], at: usize, len: usize) -> Option<String> {
    String::from_utf8(field(bytes, at, len)?.to_vec()).ok()
}

fn header_checksum(header: &[u8]) -> Option<u64> {
    let stored = octal(&header[148..156])?;
    let mut sum = 0u64;
    for (index, byte) in header.iter().enumerate() {
        sum += if (148..156).contains(&index) {
            u64::from(b' ')
        } else {
            u64::from(*byte)
        };
    }
    (sum == stored).then_some(stored)
}

pub fn from_tar_gz(archive: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    let mut inflated = Vec::new();
    let gz = GzDecoder::new(archive);
    gz.take(budgets.max_total_bytes.saturating_add(1))
        .read_to_end(&mut inflated)
        .map_err(|e| ExtractError::Invalid(format!("gzip stream failed: {e}")))?;
    if inflated.len() as u64 > budgets.max_total_bytes {
        return Err(ExtractError::Budget(format!(
            "inflated tar exceeds {} bytes",
            budgets.max_total_bytes
        )));
    }
    from_tar(&inflated, budgets)
}

fn from_tar(tar: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    let mut inventory = Inventory::default();
    let mut tally = Tally {
        budgets,
        files: 0,
        bytes: 0,
    };
    let mut at = 0usize;
    let mut long_name: Option<String> = None;
    let mut pax_path: Option<String> = None;
    while at < tar.len() {
        let rest = &tar[at..];
        if rest.len() < BLOCK {
            break; // trailing padding cut short: the archive is over
        }
        if rest[..BLOCK].iter().all(|b| *b == 0) {
            break; // end-of-archive marker
        }
        let header = &rest[..BLOCK];
        if header_checksum(header).is_none() {
            return Err(ExtractError::Invalid(format!(
                "tar header checksum mismatch at byte {at}"
            )));
        }
        let size = octal(&header[124..136]).ok_or_else(|| {
            ExtractError::Invalid(format!("tar header size at byte {at} is not octal"))
        })?;
        let typeflag = header[156];
        let data_start = at + BLOCK;
        let padded = size
            .checked_add(BLOCK as u64 - 1)
            .map(|padded| padded / BLOCK as u64 * BLOCK as u64)
            .and_then(|padded| usize::try_from(padded).ok())
            .ok_or_else(|| {
                ExtractError::Invalid(format!("tar entry size {size} at byte {at} overflows"))
            })?;
        let data_end = data_start
            .checked_add(padded)
            .filter(|end| *end <= tar.len())
            .ok_or_else(|| {
                ExtractError::Invalid(format!("tar entry at byte {at} runs past the archive"))
            })?;
        let data = &tar[data_start..data_start + size as usize];

        match typeflag {
            b'L' => {
                long_name = Some(
                    String::from_utf8(data.to_vec())
                        .map_err(|_| {
                            ExtractError::Invalid(format!(
                                "GNU long name at byte {at} is not UTF-8"
                            ))
                        })?
                        .trim_end_matches('\0')
                        .to_string(),
                );
            }
            b'x' | b'g' => {
                if typeflag == b'x' {
                    pax_path = pax_record_path(data);
                }
            }
            b'0' | b'\0' | b'5' | b'1' | b'2' | b'3' | b'4' | b'6' | b'7' => {
                let override_name = long_name.take().or_else(|| pax_path.take());
                let mut name = override_name
                    .clone()
                    .or_else(|| text_field(header, 0, 100))
                    .ok_or_else(|| {
                        ExtractError::Invalid(format!("tar entry at byte {at} has no name"))
                    })?;
                if override_name.is_none() {
                    if let Some(prefix) = text_field(header, 345, 155) {
                        if !prefix.is_empty() {
                            name = format!("{prefix}/{name}");
                        }
                    }
                }
                // Real tar programs write directory entries with a trailing
                // slash and Debian trees under `./`; both carry no path
                // meaning, and the tree root itself (`./`) is no entry.
                let name = clean_tar_name(&name);
                if name.is_empty() || name == "." {
                    // the archive root
                } else if !valid_entry_name(&name) {
                    return Err(ExtractError::Invalid(format!(
                        "tar entry name {name:?} is not a clean relative path"
                    )));
                } else {
                    match typeflag {
                        b'0' | b'\0' => {
                            tally.admit(&name, size)?;
                            inventory.files.push(Material {
                                path: name,
                                bytes: data.to_vec(),
                            });
                        }
                        b'5' => {}
                        b'1' | b'2' => inventory.skipped.push(skipped(
                            name,
                            "link",
                            "SYMLINK_NOT_FOLLOWED",
                            "archive links are recorded and never followed",
                        )),
                        _ => inventory.skipped.push(skipped(
                            name,
                            "special_file",
                            "EXCLUDED_DIRECTORY",
                            "devices, sockets and pipes are not application material",
                        )),
                    }
                }
            }
            _ => {
                // Volume labels and other metadata records: no material.
                long_name = None;
                pax_path = None;
            }
        }
        at = data_end;
    }
    Ok(inventory)
}

/// The `path` record of a PAX extended header (`N key=value\n` lines).
fn pax_record_path(data: &[u8]) -> Option<String> {
    let text = String::from_utf8(data.to_vec()).ok()?;
    for record in text.split('\n') {
        let Some((length, entry)) = record.split_once(' ') else {
            continue;
        };
        let length: usize = length.parse().ok()?;
        if length != record.len() + 1 {
            continue;
        }
        if let Some(("path", value)) = entry.split_once('=') {
            return Some(value.to_string());
        }
    }
    None
}

// ---- deb -------------------------------------------------------------------
//
// An `ar` archive: `!<arch>\n`, then 60-byte headers (name, size in ASCII
// decimal) with payloads padded to even offsets. `debian-binary` states the
// format version, `control.tar.*` is package metadata rather than
// application material, and `data.tar.*` holds the installed tree. Only
// gzip-compressed payloads are decoded; the other compressions are refused
// outright rather than extracting a hollow tree.

pub fn from_deb(archive: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    if archive.get(0..8) != Some(b"!<arch>\n") {
        return Err(ExtractError::Invalid(
            "not a Debian package (no ar magic)".into(),
        ));
    }
    let mut inventory = Inventory::default();
    let mut tally = Tally {
        budgets,
        files: 0,
        bytes: 0,
    };
    let mut at = 8usize;
    let mut saw_debian_binary = false;
    while at + 60 <= archive.len() {
        let header = &archive[at..at + 60];
        if header.iter().take(8).all(|b| *b == b'`') || header[0] == 0 {
            break; // GNU merged padding or end of members
        }
        let size_text: String = String::from_utf8_lossy(&header[48..58]).trim().to_string();
        let size: u64 = size_text.parse().map_err(|_| {
            ExtractError::Invalid(format!("ar member size {size_text:?} is not decimal"))
        })?;
        // GNU names end with `/`, BSD names with a space, padding is NUL.
        let name: String = header[0..16]
            .iter()
            .take_while(|b| **b != 0 && **b != b' ' && **b != b'/')
            .map(|b| *b as char)
            .collect();
        at += 60;
        let end = at
            .checked_add(
                usize::try_from(size)
                    .map_err(|_| ExtractError::Invalid("ar member size overflows".into()))?,
            )
            .filter(|end| *end <= archive.len())
            .ok_or_else(|| {
                ExtractError::Invalid(format!("ar member {name} runs past the archive"))
            })?;
        let data = &archive[at..end];
        at = end + usize::try_from(size % 2).unwrap_or(0); // padded to even offsets

        match name.as_str() {
            "debian-binary" => {
                if data != b"2.0\n" && data != b"2.0" {
                    return Err(ExtractError::Invalid(format!(
                        "Debian format version is {:?}, not 2.0",
                        String::from_utf8_lossy(data)
                    )));
                }
                saw_debian_binary = true;
            }
            name if name.starts_with("control.tar") => {
                inventory.skipped.push(skipped(
                    name.to_string(),
                    "debian_control_archive",
                    "EXCLUDED_DIRECTORY",
                    "package metadata, not application material",
                ));
            }
            name if name.starts_with("data.tar") => {
                let tar = match name.rsplit_once('.').map(|(_, compression)| compression) {
                    Some("gz") => gunzip(name, data, budgets)?,
                    Some("") => data.to_vec(),
                    Some(other) => {
                        return Err(ExtractError::Invalid(format!(
                            "Debian data payload uses {other} compression, which this extractor does not decode; rebuild the package with compression=gzip or unpack it"
                        )))
                    }
                    None => return Err(ExtractError::Invalid(format!("ar member {name} has no compression suffix"))),
                };
                let inner = from_tar(&tar, budgets)?;
                tally.files += inner.files.len();
                tally.bytes += inner
                    .files
                    .iter()
                    .map(|f| f.bytes.len() as u64)
                    .sum::<u64>();
                if tally.files > budgets.max_files || tally.bytes > budgets.max_total_bytes {
                    return Err(ExtractError::Budget(
                        "Debian payload exceeds the extraction budgets".into(),
                    ));
                }
                inventory.files.extend(inner.files);
                inventory.skipped.extend(inner.skipped);
            }
            _ => inventory.skipped.push(skipped(
                name.clone(),
                "ar_member",
                "EXCLUDED_DIRECTORY",
                "not application material",
            )),
        }
    }
    if !saw_debian_binary {
        return Err(ExtractError::Invalid(
            "the ar archive carries no debian-binary member".into(),
        ));
    }
    Ok(inventory)
}

fn gunzip(name: &str, data: &[u8], budgets: &Budgets) -> Result<Vec<u8>, ExtractError> {
    let mut inflated = Vec::new();
    GzDecoder::new(data)
        .take(budgets.max_total_bytes.saturating_add(1))
        .read_to_end(&mut inflated)
        .map_err(|e| ExtractError::Invalid(format!("{name}: gzip stream failed: {e}")))?;
    if inflated.len() as u64 > budgets.max_total_bytes {
        return Err(ExtractError::Budget(format!(
            "{name} inflates past {} bytes",
            budgets.max_total_bytes
        )));
    }
    Ok(inflated)
}

// ---- zip -------------------------------------------------------------------
//
// Central directory (EOCD-located) is authoritative for names, sizes,
// methods and CRC32; the local header only supplies the data offset. Stored
// (0) and deflate (8) are decoded; encryption is refused.

const EOCD: u32 = 0x0605_4b50;
const EOCD64_LOCATOR: u32 = 0x0706_4b50;
const EOCD64: u32 = 0x0606_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

pub fn from_zip(archive: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    let Some(eocd_at) = find_eocd(archive)? else {
        return Err(ExtractError::Invalid(
            "not a zip archive (no end-of-central-directory record)".into(),
        ));
    };
    let mut entries = u16_le(archive, eocd_at + 10).ok_or_else(|| {
        ExtractError::Invalid("zip end-of-central-directory record is truncated".into())
    })? as u64;
    let mut directory_at = u64::from(u32_le(archive, eocd_at + 16).ok_or_else(|| {
        ExtractError::Invalid("zip end-of-central-directory record is truncated".into())
    })?);
    // ZIP64: the small fields hold 0xFFFF/0xFFFFFFFF and the locator points
    // at the 64-bit end-of-central-directory record.
    if entries == 0xFFFF || directory_at == 0xFFFF_FFFF {
        let locator_at = eocd_at
            .checked_sub(20)
            .ok_or_else(|| ExtractError::Invalid("zip claims ZIP64 but has no locator".into()))?;
        if u32_le(archive, locator_at) != Some(EOCD64_LOCATOR) {
            return Err(ExtractError::Invalid(
                "zip claims ZIP64 but its locator is missing".into(),
            ));
        }
        let record_at = u64::from(
            u32_le(archive, locator_at + 8)
                .ok_or_else(|| ExtractError::Invalid("zip ZIP64 locator is truncated".into()))?,
        );
        let at = usize::try_from(record_at)
            .ok()
            .filter(|at| u32_le(archive, *at) == Some(EOCD64))
            .ok_or_else(|| ExtractError::Invalid("zip ZIP64 record is missing".into()))?;
        entries = u64::from_le_bytes(
            archive
                .get(at + 32..at + 40)
                .and_then(|b| b.try_into().ok())
                .ok_or_else(|| ExtractError::Invalid("zip ZIP64 record is truncated".into()))?,
        );
        directory_at = u64::from_le_bytes(
            archive
                .get(at + 48..at + 56)
                .and_then(|b| b.try_into().ok())
                .ok_or_else(|| ExtractError::Invalid("zip ZIP64 record is truncated".into()))?,
        );
    }

    let mut inventory = Inventory::default();
    let mut tally = Tally {
        budgets,
        files: 0,
        bytes: 0,
    };
    let mut at = usize::try_from(directory_at)
        .map_err(|_| ExtractError::Invalid("zip directory offset overflows".into()))?;
    for _ in 0..entries {
        if u32_le(archive, at) != Some(CENTRAL) {
            return Err(ExtractError::Invalid(
                "zip central directory is corrupt or truncated".into(),
            ));
        }
        let flags = u16_le(archive, at + 8).ok_or_else(|| {
            ExtractError::Invalid("zip central directory entry is truncated".into())
        })?;
        if flags & 1 != 0 {
            return Err(ExtractError::Invalid(
                "zip entries are encrypted, which this extractor refuses".into(),
            ));
        }
        let method = u16_le(archive, at + 10).unwrap_or(0);
        let mut compressed_size = u64::from(u32_le(archive, at + 20).unwrap_or(0));
        let mut uncompressed_size = u64::from(u32_le(archive, at + 24).unwrap_or(0));
        let name_length = u16_le(archive, at + 28).unwrap_or(0) as usize;
        let extra_length = u16_le(archive, at + 30).unwrap_or(0) as usize;
        let comment_length = u16_le(archive, at + 32).unwrap_or(0) as usize;
        let local_offset = u64::from(u32_le(archive, at + 42).unwrap_or(0));
        let crc = u32_le(archive, at + 16).unwrap_or(0);
        let name_at = at + 46;
        let name = String::from_utf8(
            archive
                .get(name_at..name_at + name_length)
                .ok_or_else(|| {
                    ExtractError::Invalid("zip central directory name is truncated".into())
                })?
                .to_vec(),
        )
        .map_err(|_| ExtractError::Invalid("zip entry name is not UTF-8".into()))?;
        let extra = archive
            .get(name_at + name_length..name_at + name_length + extra_length)
            .ok_or_else(|| ExtractError::Invalid("zip extra field is truncated".into()))?;
        // ZIP64 extended information (id 0x0001) overrides the 32-bit sizes
        // in central order: uncompressed, then compressed.
        let mut extra_at = 0usize;
        while extra_at + 4 <= extra.len() {
            let id = u16_le(extra, extra_at).unwrap_or(0);
            let size = u16_le(extra, extra_at + 2).unwrap_or(0) as usize;
            let body = extra.get(extra_at + 4..extra_at + 4 + size).unwrap_or(&[]);
            if id == 0x0001 {
                let mut field = 0usize;
                if uncompressed_size == 0xFFFF_FFFF && field + 8 <= body.len() {
                    if let Some(b) = body.get(field..field + 8) {
                        uncompressed_size = u64::from_le_bytes(b.try_into().expect("8 bytes"));
                    }
                    field += 8;
                }
                if compressed_size == 0xFFFF_FFFF && field + 8 <= body.len() {
                    if let Some(b) = body.get(field..field + 8) {
                        compressed_size = u64::from_le_bytes(b.try_into().expect("8 bytes"));
                    }
                }
            }
            extra_at += 4 + size;
        }

        if !valid_entry_name(&name) {
            return Err(ExtractError::Invalid(format!(
                "zip entry name {name:?} is not a clean relative path"
            )));
        }
        if !name.ends_with('/') {
            let data = zip_entry_data(archive, local_offset, compressed_size, method)?;
            if std::env::var_os("ZIP_DEBUG").is_some() {
                eprintln!("[zip debug] {name} method {method} compressed {} uncompressed {uncompressed_size} crc {crc:#010x} data {} bytes", compressed_size, data.len());
            }
            let inflated = inflate(&name, &data, method, uncompressed_size, budgets)?;
            let actual = crc32fast::hash(&inflated);
            if actual != crc {
                return Err(ExtractError::Invalid(format!(
                    "zip CRC32 mismatch for {name}: directory says {crc:#010x}, bytes hash to {actual:#010x}"
                )));
            }
            tally.admit(&name, uncompressed_size)?;
            inventory.files.push(Material {
                path: name,
                bytes: inflated,
            });
        }
        at = name_at + name_length + extra_length + comment_length;
    }
    Ok(inventory)
}

/// The EOCD record: searched from the back because archives may carry a
/// comment of unbounded length.
fn find_eocd(archive: &[u8]) -> Result<Option<usize>, ExtractError> {
    let scan_from = archive.len().saturating_sub(66 * 1024);
    let window = &archive[scan_from..];
    if window.len() < 22 {
        return Ok(None);
    }
    for at in (0..=window.len() - 22).rev() {
        if u32_le(window, at) == Some(EOCD) {
            return Ok(Some(scan_from + at));
        }
    }
    Ok(None)
}

/// The stored bytes of one entry: after its local header's own name and
/// extra lengths.
fn zip_entry_data(
    archive: &[u8],
    local_offset: u64,
    compressed_size: u64,
    method: u16,
) -> Result<Vec<u8>, ExtractError> {
    let at = usize::try_from(local_offset)
        .map_err(|_| ExtractError::Invalid("zip local header offset overflows".into()))?;
    if u32_le(archive, at) != Some(LOCAL) {
        return Err(ExtractError::Invalid(
            "zip local header is missing where the directory points".into(),
        ));
    }
    // The local header is not authoritative for sizes, but an encryption
    // marker there must be honoured even if the directory lost the bit.
    if u16_le(archive, at + 6).unwrap_or(0) & 1 != 0 {
        return Err(ExtractError::Invalid(
            "zip entry is marked encrypted in its local header, which this extractor refuses"
                .into(),
        ));
    }
    let name_length = u16_le(archive, at + 26)
        .ok_or_else(|| ExtractError::Invalid("zip local header is truncated".into()))?
        as usize;
    let extra_length = u16_le(archive, at + 28)
        .ok_or_else(|| ExtractError::Invalid("zip local header is truncated".into()))?
        as usize;
    let start = at
        .checked_add(30)
        .and_then(|start| start.checked_add(name_length + extra_length))
        .ok_or_else(|| ExtractError::Invalid("zip local header lengths overflow".into()))?;
    let end = start
        .checked_add(
            usize::try_from(compressed_size)
                .map_err(|_| ExtractError::Invalid("zip entry compressed size overflows".into()))?,
        )
        .filter(|end| *end <= archive.len())
        .ok_or_else(|| {
            ExtractError::Invalid(format!(
                "zip entry with method {method} runs past the archive"
            ))
        })?;
    Ok(archive[start..end].to_vec())
}

/// Inflates one entry under the file and total budgets.
fn inflate(
    name: &str,
    data: &[u8],
    method: u16,
    uncompressed_size: u64,
    budgets: &Budgets,
) -> Result<Vec<u8>, ExtractError> {
    if uncompressed_size > budgets.max_file_bytes {
        return Err(ExtractError::Budget(format!(
            "{name} inflates to {uncompressed_size} bytes, over the {} byte file limit",
            budgets.max_file_bytes
        )));
    }
    let cap = uncompressed_size
        .checked_add(1)
        .and_then(|cap| usize::try_from(cap).ok())
        .ok_or_else(|| ExtractError::Invalid("zip entry size overflows".into()))?;
    let mut inflated = Vec::new();
    match method {
        0 => inflated = data.to_vec(),
        8 => {
            DeflateDecoder::new(data)
                .take(cap as u64)
                .read_to_end(&mut inflated)
                .map_err(|e| {
                    ExtractError::Invalid(format!("zip deflate failed for {name}: {e}"))
                })?;
        }
        other => {
            return Err(ExtractError::Invalid(format!(
                "zip compression method {other} for {name} is not supported"
            )))
        }
    }
    if inflated.len() as u64 != uncompressed_size {
        return Err(ExtractError::Invalid(format!(
            "zip entry {name} inflates to {} bytes, not the {} its directory claims",
            inflated.len(),
            uncompressed_size
        )));
    }
    Ok(inflated)
}

// ---- rpm -------------------------------------------------------------------
//
// A 96-byte lead (magic `0xEDABEEDB`, major version 3), then a signature
// header and the main header — each beginning `0x8EADE681` followed by a
// reserved word, the index count and the data store size — then the payload:
// a cpio archive in `newc` format under the payload compression the header
// records. Only gzip-compressed payloads are decoded; the other compressions
// are refused with a rebuild note, as for Debian packages. The lead name and
// the header metadata (which package, which release) are not application
// material; the installed data tree is.

const RPM_LEAD_MAGIC: [u8; 4] = [0xED, 0xAB, 0xEE, 0xDB];
const RPM_HEADER_MAGIC: [u8; 4] = [0x8E, 0xAD, 0xE6, 0x81];

const RPM_TAG_PAYLOADFORMAT: u32 = 1124;
const RPM_TAG_PAYLOADCOMPRESSOR: u32 = 1125;

/// One RPM header: its index entries and the data store they index.
struct RpmHeader<'a> {
    entries: Vec<(u32, u32, u32, u32)>,
    store: &'a [u8],
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn rpm_header_at<'a>(
    archive: &'a [u8],
    at: usize,
    budgets: &Budgets,
) -> Result<(RpmHeader<'a>, usize), ExtractError> {
    if archive.get(at..at + 4) != Some(&RPM_HEADER_MAGIC[..]) {
        return Err(ExtractError::Invalid(format!(
            "RPM header magic missing at byte {at}"
        )));
    }
    let nindex = u32_be(archive, at + 8)
        .ok_or_else(|| ExtractError::Invalid("RPM header is truncated (no index count)".into()))?;
    let hsize = u32_be(archive, at + 12)
        .ok_or_else(|| ExtractError::Invalid("RPM header is truncated (no store size)".into()))?;
    if nindex > 100_000 || u64::from(hsize) > budgets.max_file_bytes {
        return Err(ExtractError::Budget(format!(
            "RPM header claims {nindex} index entries and a {hsize} byte store"
        )));
    }
    let nindex = nindex as usize;
    let hsize = hsize as usize;
    let store_at = at + 16 + nindex * 16;
    let end = store_at
        .checked_add(hsize)
        .filter(|end| *end <= archive.len())
        .ok_or_else(|| ExtractError::Invalid("RPM header store runs past the archive".into()))?;
    let mut entries = Vec::with_capacity(nindex);
    for index in 0..nindex {
        let at = at + 16 + index * 16;
        entries.push((
            u32_be(archive, at)
                .ok_or_else(|| ExtractError::Invalid("RPM index entry is truncated".into()))?,
            u32_be(archive, at + 4)
                .ok_or_else(|| ExtractError::Invalid("RPM index entry is truncated".into()))?,
            u32_be(archive, at + 8)
                .ok_or_else(|| ExtractError::Invalid("RPM index entry is truncated".into()))?,
            u32_be(archive, at + 12)
                .ok_or_else(|| ExtractError::Invalid("RPM index entry is truncated".into()))?,
        ));
    }
    Ok((
        RpmHeader {
            entries,
            store: &archive[store_at..end],
        },
        end,
    ))
}

/// A header string entry (type 6): `count` bytes in the store, NUL-terminated.
fn rpm_string(header: &RpmHeader<'_>, tag: u32) -> Option<String> {
    let &(found, kind, offset, count) = header
        .entries
        .iter()
        .find(|&&(entry_tag, _, _, _)| entry_tag == tag)?;
    if found != tag || kind != 6 {
        return None;
    }
    let bytes = header
        .store
        .get(offset as usize..offset as usize + count as usize)?;
    let text = String::from_utf8_lossy(bytes);
    Some(text.trim_end_matches('\0').to_string())
}

pub fn from_rpm(archive: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    if archive.get(0..4) != Some(&RPM_LEAD_MAGIC[..]) {
        return Err(ExtractError::Invalid(
            "not an RPM package (no lead magic)".into(),
        ));
    }
    if archive.get(4).copied().unwrap_or(0) != 3 {
        return Err(ExtractError::Invalid(format!(
            "RPM lead version {} is not 3",
            archive.get(4).copied().unwrap_or(0)
        )));
    }
    // The signature header sits at 96 and the main header follows on an
    // 8-byte boundary. Packages without a signature header start the main
    // header directly at 96; the header magic after the first header decides
    // which layout this is.
    let (first, first_end) = rpm_header_at(archive, 96, budgets)?;
    let after = first_end.div_ceil(8) * 8;
    let (main, payload_at) = if archive.get(after..after + 4) == Some(&RPM_HEADER_MAGIC[..]) {
        rpm_header_at(archive, after, budgets)?
    } else {
        (first, first_end)
    };
    let format = rpm_string(&main, RPM_TAG_PAYLOADFORMAT);
    if let Some(format) = format.as_deref() {
        if format != "cpio" {
            return Err(ExtractError::Invalid(format!(
                "RPM payload format is {format:?}, which this extractor does not decode"
            )));
        }
    }
    let compressor = rpm_string(&main, RPM_TAG_PAYLOADCOMPRESSOR);
    let raw_payload = archive
        .get(payload_at..)
        .ok_or_else(|| ExtractError::Invalid("RPM payload is missing".into()))?;
    let cpio = match compressor.as_deref() {
        Some("gzip") => gunzip("rpm payload", raw_payload, budgets)?,
        Some("") | Some("none") | None => {
            if raw_payload.first() == Some(&0x1F) && raw_payload.get(1) == Some(&0x8B) {
                // The header names no compressor; the payload is gzip anyway.
                gunzip("rpm payload", raw_payload, budgets)?
            } else {
                raw_payload.to_vec()
            }
        }
        Some(other) => {
            return Err(ExtractError::Invalid(format!(
                "RPM payload uses {other} compression, which this extractor does not decode; rebuild the package with compression=gzip or unpack it"
            )))
        }
    };
    from_cpio(&cpio, budgets)
}

/// One entry of a cpio `newc` archive: the 6-byte magic `"070701"` (or
/// `"070702"`, which adds a per-file checksum), then thirteen 8-hex-digit
/// fields, then the file name (its length includes the NUL), the data, and
/// each padded to four bytes. The archive ends at a `"TRAILER!!!"` entry.
fn cpio_field(header: &[u8], index: usize) -> Option<u64> {
    let at = 6 + index * 8;
    let text: String = String::from_utf8_lossy(header.get(at..at + 8)?).into_owned();
    u64::from_str_radix(text.trim(), 16).ok()
}

fn from_cpio(cpio: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    let mut inventory = Inventory::default();
    let mut tally = Tally {
        budgets,
        files: 0,
        bytes: 0,
    };
    let mut at = 0usize;
    while at + 110 <= cpio.len() {
        let magic = &cpio[at..at + 6];
        if magic != b"070701" && magic != b"070702" {
            // Trailing NUL padding after the trailer is allowed.
            if cpio[at..].iter().all(|b| *b == 0) {
                break;
            }
            return Err(ExtractError::Invalid(format!(
                "cpio entry at byte {at} has magic {}, not 070701 or 070702",
                String::from_utf8_lossy(magic)
            )));
        }
        let mode = cpio_field(cpio, 2).ok_or_else(|| {
            ExtractError::Invalid(format!("cpio entry at byte {at} has no mode field"))
        })?;
        let filesize = cpio_field(cpio, 7).ok_or_else(|| {
            ExtractError::Invalid(format!("cpio entry at byte {at} has no size field"))
        })?;
        let namesize = cpio_field(cpio, 12).ok_or_else(|| {
            ExtractError::Invalid(format!("cpio entry at byte {at} has no name size field"))
        })?;
        if namesize == 0 || namesize > budgets.max_file_bytes {
            return Err(ExtractError::Invalid(format!(
                "cpio entry at byte {at} has name size {namesize}"
            )));
        }
        let namesize = namesize as usize;
        let name_at = at + 110;
        let name_end = name_at
            .checked_add(namesize)
            .filter(|end| *end <= cpio.len())
            .ok_or_else(|| {
                ExtractError::Invalid(format!(
                    "cpio entry name at byte {at} runs past the archive"
                ))
            })?;
        let name = String::from_utf8(cpio[name_at..name_end].to_vec())
            .map_err(|_| {
                ExtractError::Invalid(format!("cpio entry name at byte {at} is not UTF-8"))
            })?
            .trim_end_matches('\0')
            .to_string();
        let data_at = (name_end + 3) / 4 * 4;
        let data_end = data_at
            .checked_add(
                usize::try_from(filesize)
                    .map_err(|_| ExtractError::Invalid("cpio entry size overflows".into()))?,
            )
            .filter(|end| *end <= cpio.len())
            .ok_or_else(|| {
                ExtractError::Invalid(format!(
                    "cpio entry {name} at byte {at} runs past the archive"
                ))
            })?;
        let data = &cpio[data_at..data_end];
        at = (data_end + 3) / 4 * 4;

        if name == "TRAILER!!!" {
            break;
        }
        let name = clean_tar_name(&name);
        if name.is_empty() || name == "." {
            continue; // the archive root
        }
        if !valid_entry_name(&name) {
            return Err(ExtractError::Invalid(format!(
                "cpio entry name {name:?} is not a clean relative path"
            )));
        }
        match mode & 0o170_000 {
            0o100_000 => {
                tally.admit(&name, filesize)?;
                inventory.files.push(Material {
                    path: name,
                    bytes: data.to_vec(),
                });
            }
            0o040_000 => {}
            0o120_000 => inventory.skipped.push(skipped(
                name,
                "symbolic_link",
                "SYMLINK_NOT_FOLLOWED",
                "archive links are recorded and never followed",
            )),
            _ => inventory.skipped.push(skipped(
                name,
                "special_file",
                "EXCLUDED_DIRECTORY",
                "devices, sockets and pipes are not application material",
            )),
        }
    }
    Ok(inventory)
}
