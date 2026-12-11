//! Type-2 AppImage: an ELF runtime stub followed by a squashfs 4.0 image,
//! located by its `hsqs` magic and decoded in memory under the same budgets
//! and refusal discipline as every other packed target. Only gzip-compressed
//! squashfs images are decoded; the other compressions are refused with a
//! rebuild note. Type-1 AppImages (ISO 9660 hybrids) are refused: their
//! container is a different format, not a squashfs image with a stub.
//!
//! Nothing is written to disk, so image paths can never escape a root, and
//! every structural offset is bounds-checked against the image itself.

use crate::archive::valid_entry_name as is_valid_entry_name;
use crate::material::{Budgets, Inventory, Material, Skipped, Tally};
use crate::ExtractError;
use flate2::read::DeflateDecoder;
use std::io::Read;

const SQUASHFS_MAGIC: [u8; 4] = *b"hsqs";
const SQUASHFS_MAJOR: u16 = 4;
const COMPRESSION_GZIP: u16 = 1;
const METADATA_MAX: usize = 8192;
const FRAGMENT_ENTRY: usize = 16;
const FRAGMENTS_PER_TABLE_BLOCK: u64 = (METADATA_MAX / FRAGMENT_ENTRY) as u64;
const NO_FRAGMENT: u32 = 0xFFFF_FFFF;
const APPIMAGE_SCAN: u64 = 16 << 20;
/// The first data block starts immediately after the superblock (gzip
/// images carry no compression-options block).
const DATA_START: u64 = 96;

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn le64(bytes: &[u8], at: usize) -> Option<u64> {
    bytes
        .get(at..at + 8)
        .map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

fn le16_at(bytes: &[u8], at: usize) -> Result<u16, ExtractError> {
    le16(bytes, at).ok_or_else(|| ExtractError::Invalid("squashfs image is truncated".into()))
}

fn le32_at(bytes: &[u8], at: usize) -> Result<u32, ExtractError> {
    le32(bytes, at).ok_or_else(|| ExtractError::Invalid("squashfs image is truncated".into()))
}

fn le64_at(bytes: &[u8], at: usize) -> Result<u64, ExtractError> {
    le64(bytes, at).ok_or_else(|| ExtractError::Invalid("squashfs image is truncated".into()))
}

/// Locates the squashfs image inside a type-2 AppImage: the first `hsqs`
/// magic within the scan bound (the ELF runtime stub never carries one).
/// A bare squashfs image starts with the magic at zero, so both shapes are
/// accepted; anything else is refused.
pub fn from_app_image(bytes: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    if bytes.len() > 0x8006 && &bytes[0x8001..0x8006] == b"CD001" {
        return Err(ExtractError::Invalid(
            "type-1 AppImage (an ISO 9660 hybrid) is not supported; supply a type-2 AppImage"
                .into(),
        ));
    }
    let scan = usize::try_from(APPIMAGE_SCAN)
        .map(|bound| bound.min(bytes.len()))
        .unwrap_or(bytes.len());
    let at = bytes[..scan]
        .windows(4)
        .position(|window| window == SQUASHFS_MAGIC)
        .ok_or_else(|| {
            ExtractError::Invalid(
                "no squashfs image found (an AppImage carries one behind its runtime stub)".into(),
            )
        })?;
    from_squashfs(&bytes[at..], budgets)
}

struct Superblock {
    block_size: u32,
    fragments: u32,
    root_inode: u64,
    inode_table: u64,
    directory_table: u64,
    fragment_table: u64,
    used: u64,
}

fn superblock(image: &[u8]) -> Result<Superblock, ExtractError> {
    if image.get(0..4) != Some(&SQUASHFS_MAGIC[..]) {
        return Err(ExtractError::Invalid(
            "not a squashfs image (no hsqs magic)".into(),
        ));
    }
    let block_size = le32_at(image, 12)?;
    let fragments = le32_at(image, 16)?;
    let compression = le16_at(image, 20)?;
    let block_log = le16_at(image, 22)?;
    let major = le16_at(image, 28)?;
    let root_inode = le64_at(image, 32)?;
    let used = le64_at(image, 40)?;
    let inode_table = le64_at(image, 48)?;
    let directory_table = le64_at(image, 56)?;
    let fragment_table = le64_at(image, 80)?;
    if major != SQUASHFS_MAJOR {
        return Err(ExtractError::Invalid(format!(
            "squashfs image major version {major} is not {SQUASHFS_MAJOR}"
        )));
    }
    if block_size != 1 << block_log || block_size < 4096 || block_size > 1 << 20 {
        return Err(ExtractError::Invalid(format!(
            "squashfs block size {block_size} does not match its block log {block_log}"
        )));
    }
    if compression != COMPRESSION_GZIP {
        return Err(ExtractError::Invalid(format!(
            "squashfs compression {compression} is not supported; this extractor decodes gzip images only, so rebuild with -comp gzip or supply another target"
        )));
    }
    for (name, at) in [
        ("inode table", inode_table),
        ("directory table", directory_table),
    ] {
        if at >= used {
            return Err(ExtractError::Invalid(format!(
                "squashfs {name} at byte {at} lies outside the image's used bytes"
            )));
        }
    }
    if used > image.len() as u64 {
        return Err(ExtractError::Invalid(format!(
            "squashfs image claims {used} used bytes but carries {}",
            image.len()
        )));
    }
    Ok(Superblock {
        block_size,
        fragments,
        root_inode,
        inode_table,
        directory_table,
        fragment_table,
        used,
    })
}

/// The squashfs reader over one image's bytes. Metadata blocks carry a
/// 2-byte length header (high bit set: stored raw); data blocks carry their
/// length in the owning inode's block list (bit 24 set: stored raw); the
/// fragment table is a table of u64 block pointers whose blocks are either
/// deflate streams (self-terminating) or the raw entries themselves.
struct Image<'a> {
    bytes: &'a [u8],
    superblock: Superblock,
}

impl<'a> Image<'a> {
    fn inflate(name: &str, raw: &[u8], cap: usize) -> Result<Vec<u8>, ExtractError> {
        let mut out = Vec::new();
        DeflateDecoder::new(raw)
            .take(cap as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|e| ExtractError::Invalid(format!("squashfs {name}: deflate failed: {e}")))?;
        if out.len() > cap {
            return Err(ExtractError::Budget(format!(
                "squashfs {name} inflates past {cap} bytes"
            )));
        }
        Ok(out)
    }

    /// One metadata block at a byte offset: its bytes and the offset of the
    /// next block. Inodes never span metadata blocks, so a block boundary
    /// ends an inode.
    fn metadata(&self, at: u64, name: &str) -> Result<(Vec<u8>, u64), ExtractError> {
        let at = usize::try_from(at)
            .map_err(|_| ExtractError::Invalid("squashfs table offset overflows".into()))?;
        let header = le16_at(self.bytes, at)? as usize;
        let len = header & 0x7FFF;
        if len == 0 {
            return Err(ExtractError::Invalid(format!(
                "squashfs {name} metadata block at byte {at} is empty"
            )));
        }
        let raw = self.bytes.get(at + 2..at + 2 + len).ok_or_else(|| {
            ExtractError::Invalid("squashfs metadata block runs past the image".into())
        })?;
        if header & 0x8000 != 0 {
            Ok((raw.to_vec(), at as u64 + 2 + len as u64))
        } else {
            let out = Self::inflate(name, raw, METADATA_MAX)?;
            Ok((out, at as u64 + 2 + len as u64))
        }
    }

    /// The uncompressed bytes of the metadata block `index` blocks into the
    /// table at `start`, where blocks are counted as in the inode's 16-bit
    /// block field.
    fn metadata_by_index(
        &self,
        start: u64,
        index: u32,
        name: &str,
    ) -> Result<Vec<u8>, ExtractError> {
        let mut at = start;
        let mut remaining = index;
        loop {
            let (block, next) = self.metadata(at, name)?;
            if remaining == 0 {
                return Ok(block);
            }
            remaining -= 1;
            if next > self.superblock.used {
                return Err(ExtractError::Invalid(format!(
                    "squashfs {name} table runs past the image's used bytes"
                )));
            }
            at = next;
        }
    }

    /// One file data block: `stored` bytes at a byte offset, deflated unless
    /// the inode's block-list entry marked it stored, at most `expected`
    /// bytes once inflated.
    fn data_block(
        &self,
        at: u64,
        stored: u32,
        compressed: bool,
        expected: usize,
        name: &str,
    ) -> Result<Vec<u8>, ExtractError> {
        let at = usize::try_from(at)
            .map_err(|_| ExtractError::Invalid("squashfs data offset overflows".into()))?;
        let raw = self.bytes.get(at..at + stored as usize).ok_or_else(|| {
            ExtractError::Invalid("squashfs data block runs past the image".into())
        })?;
        if compressed {
            Self::inflate(name, raw, expected)
        } else if raw.len() == expected {
            Ok(raw.to_vec())
        } else {
            Err(ExtractError::Invalid(format!(
                "squashfs stored block for {name} is {} bytes, not the expected {expected}",
                raw.len()
            )))
        }
    }

    /// The fragment entry for `index`: the u64 index table at
    /// `fragment_table_start` points at consecutive table blocks carrying
    /// 16-byte entries. Each block is tried as a deflate stream, whose end
    /// is self-describing, and otherwise taken as the raw entries.
    fn fragment(&self, index: u32) -> Result<(u64, u32), ExtractError> {
        let superblock = &self.superblock;
        if superblock.fragments == 0 || superblock.fragment_table == 0 {
            return Err(ExtractError::Invalid(
                "squashfs image declares no fragments but an inode uses one".into(),
            ));
        }
        if u64::from(index) >= u64::from(superblock.fragments) {
            return Err(ExtractError::Invalid(format!(
                "squashfs fragment index {index} is outside the {} declared fragments",
                superblock.fragments
            )));
        }
        let indices = (u64::from(superblock.fragments) + FRAGMENTS_PER_TABLE_BLOCK - 1)
            / FRAGMENTS_PER_TABLE_BLOCK;
        let block_index = u64::from(index) / FRAGMENTS_PER_TABLE_BLOCK;
        let within = (u64::from(index) % FRAGMENTS_PER_TABLE_BLOCK) as usize * FRAGMENT_ENTRY;
        let table_at = usize::try_from(superblock.fragment_table).map_err(|_| {
            ExtractError::Invalid("squashfs fragment table offset overflows".into())
        })?;
        let mut start = 0u64;
        for i in 0..=block_index {
            start = le64_at(self.bytes, table_at + i as usize * 8)?;
        }
        if block_index >= indices {
            return Err(ExtractError::Invalid(
                "squashfs fragment index runs past its table".into(),
            ));
        }
        let start = usize::try_from(start).map_err(|_| {
            ExtractError::Invalid("squashfs fragment block offset overflows".into())
        })?;
        let tail = self.bytes.get(start..).unwrap_or(&[]);
        let entries_in_block = (FRAGMENTS_PER_TABLE_BLOCK
            .min(u64::from(superblock.fragments) - block_index * FRAGMENTS_PER_TABLE_BLOCK))
            as usize;
        let expected = entries_in_block * FRAGMENT_ENTRY;
        let block = match Self::inflate("fragment table", tail, expected) {
            Ok(bytes) if bytes.len() == expected => bytes,
            _ if tail.len() >= expected => tail[..expected].to_vec(),
            _ => {
                return Err(ExtractError::Invalid(
                    "squashfs fragment table block is truncated".into(),
                ))
            }
        };
        let entry_start = le64(&block, within)
            .ok_or_else(|| ExtractError::Invalid("squashfs fragment entry is truncated".into()))?;
        let entry_size = le32(&block, within + 8)
            .ok_or_else(|| ExtractError::Invalid("squashfs fragment entry is truncated".into()))?;
        Ok((entry_start, entry_size))
    }

    /// The uncompressed bytes of the directory table from a byte offset:
    /// `total` bytes across consecutive metadata blocks, cut at `total`
    /// because a directory's declared size may end inside the last block.
    fn directory(&self, at: u64, total: usize, name: &str) -> Result<Vec<u8>, ExtractError> {
        let mut out = Vec::with_capacity(total);
        let mut at = at;
        while out.len() < total {
            let (block, next) = self.metadata(at, name)?;
            let take = block.len().min(total - out.len());
            out.extend_from_slice(&block[..take]);
            if next <= at {
                return Err(ExtractError::Invalid(
                    "squashfs directory table does not advance".into(),
                ));
            }
            at = next;
        }
        Ok(out)
    }
}

/// An inode of the kinds the extractor walks: directories and files carry
/// their layout; every other kind is recorded as a skip.
enum Inode {
    Dir {
        start_block: u32,
        file_size: usize,
    },
    File {
        start_block: u32,
        fragment: u32,
        block_offset: u32,
        file_size: u64,
        block_list: Vec<u32>,
    },
    Link,
    Special(&'static str),
}

/// How many data blocks a file carries: all of them when no fragment holds
/// the tail, otherwise only the full blocks.
fn block_count(file_size: u64, block_size: u64, fragment: u32) -> u32 {
    if fragment == NO_FRAGMENT {
        ((file_size + block_size - 1) / block_size) as u32
    } else {
        (file_size / block_size) as u32
    }
}

fn read_block_list(data: &[u8], cursor: &mut usize, blocks: u32) -> Result<Vec<u32>, ExtractError> {
    let mut list = Vec::with_capacity(blocks as usize);
    for _ in 0..blocks {
        list.push(le32_at(data, *cursor)?);
        *cursor += 4;
    }
    Ok(list)
}

fn parse_inode(image: &Image<'_>, block: u32, offset: u16) -> Result<Inode, ExtractError> {
    let data = image.metadata_by_index(image.superblock.inode_table, block, "inode")?;
    let at = usize::from(offset);
    let kind = le16_at(&data, at)?;
    let mut cursor = at + 12; // type, mode, uid, guid, mtime
    let take32 = |cursor: &mut usize| -> Result<u32, ExtractError> {
        let value = le32_at(&data, *cursor)?;
        *cursor += 4;
        Ok(value)
    };
    match kind {
        1 => {
            let start_block = take32(&mut cursor)?;
            cursor += 4; // nlink
            let file_size = usize::from(le16_at(&data, cursor)?);
            Ok(Inode::Dir {
                start_block,
                file_size,
            })
        }
        8 => {
            cursor += 4; // nlink
            let file_size = take32(&mut cursor)? as usize;
            let start_block = take32(&mut cursor)?;
            cursor += 4; // i_parent
            let index_count = le16_at(&data, cursor)?;
            cursor += 2; // offset
            cursor += 4; // xattr
                         // Skip the directory index entries — 12 bytes plus a name of
                         // `size + 1` bytes each. They only speed up lookups; the blocks
                         // that follow hold every entry.
            for _ in 0..index_count {
                let size = usize::from(le16_at(&data, cursor + 8)?);
                cursor += 12 + size + 1;
            }
            if cursor > data.len() {
                return Err(ExtractError::Invalid(
                    "squashfs directory index runs past its metadata block".into(),
                ));
            }
            Ok(Inode::Dir {
                start_block,
                file_size,
            })
        }
        2 => {
            let start_block = take32(&mut cursor)?;
            let fragment = take32(&mut cursor)?;
            let block_offset = take32(&mut cursor)?;
            let file_size = u64::from(take32(&mut cursor)?);
            let blocks = block_count(file_size, u64::from(image.superblock.block_size), fragment);
            let block_list = read_block_list(&data, &mut cursor, blocks)?;
            Ok(Inode::File {
                start_block,
                fragment,
                block_offset,
                file_size,
                block_list,
            })
        }
        9 => {
            let start_block = take32(&mut cursor)?;
            let file_size = le64_at(&data, cursor)?;
            cursor += 8;
            cursor += 8; // sparse
            cursor += 4; // nlink
            let fragment = take32(&mut cursor)?;
            let block_offset = take32(&mut cursor)?;
            cursor += 4; // xattr
            let blocks = block_count(file_size, u64::from(image.superblock.block_size), fragment);
            let block_list = read_block_list(&data, &mut cursor, blocks)?;
            Ok(Inode::File {
                start_block,
                fragment,
                block_offset,
                file_size,
                block_list,
            })
        }
        3 | 10 => Ok(Inode::Link),
        4 => Ok(Inode::Special("block device")),
        5 => Ok(Inode::Special("character device")),
        6 => Ok(Inode::Special("fifo")),
        7 => Ok(Inode::Special("socket")),
        11..=14 => Ok(Inode::Special("extended special file")),
        other => Err(ExtractError::Invalid(format!(
            "squashfs inode type {other} is not one this extractor knows"
        ))),
    }
}

/// Reads the image's whole file tree into an inventory: directories are
/// walked in table order, regular files become material, links and special
/// files are recorded and skipped.
pub fn from_squashfs(image: &[u8], budgets: &Budgets) -> Result<Inventory, ExtractError> {
    let superblock = superblock(image)?;
    let image = Image {
        bytes: image,
        superblock,
    };

    let mut inventory = Inventory::default();
    let mut tally = Tally {
        budgets,
        files: 0,
        bytes: 0,
    };

    let mut queue = vec![(
        String::new(),
        (image.superblock.root_inode >> 16) as u32,
        image.superblock.root_inode as u16,
        0usize,
    )];
    while let Some((path, block, offset, depth)) = queue.pop() {
        if depth > budgets.max_depth {
            return Err(ExtractError::Budget(format!(
                "squashfs tree nesting deeper than {}",
                budgets.max_depth
            )));
        }
        match parse_inode(&image, block, offset)? {
            Inode::Dir {
                start_block,
                file_size,
            } => {
                let at = image.superblock.directory_table + u64::from(start_block);
                let table = image.directory(at, file_size, &path)?;
                let mut pos = 0usize;
                while pos + 12 <= file_size {
                    let count = le32(&table, pos).ok_or_else(|| {
                        ExtractError::Invalid("squashfs directory block is truncated".into())
                    })?;
                    let inode_block = le32(&table, pos + 4).ok_or_else(|| {
                        ExtractError::Invalid("squashfs directory block is truncated".into())
                    })?;
                    pos += 12;
                    // `count` is the number of entries minus one.
                    for _ in 0..=count {
                        if pos + 8 > table.len() {
                            return Err(ExtractError::Invalid(
                                "squashfs directory entry runs past its block".into(),
                            ));
                        }
                        let entry_offset = le16(&table, pos).unwrap_or(0);
                        let kind = le16(&table, pos + 4).unwrap_or(0);
                        let size = usize::from(le16(&table, pos + 6).unwrap_or(0));
                        pos += 8;
                        if pos + size + 1 > table.len() {
                            return Err(ExtractError::Invalid(
                                "squashfs directory name runs past its block".into(),
                            ));
                        }
                        // Names carry `size + 1` bytes: the name plus its
                        // terminating NUL, where `size` is the length.
                        let name = String::from_utf8(table[pos..pos + size + 1].to_vec())
                            .map_err(|_| {
                                ExtractError::Invalid("squashfs directory name is not UTF-8".into())
                            })?
                            .trim_end_matches('\0')
                            .to_string();
                        pos += size + 1;
                        if !is_valid_entry_name(&name) {
                            return Err(ExtractError::Invalid(format!(
                                "squashfs directory name {name:?} is not a single path component"
                            )));
                        }
                        let child = if path.is_empty() {
                            name.clone()
                        } else {
                            format!("{path}/{name}")
                        };
                        match kind {
                            1 | 8 => queue.push((child, inode_block, entry_offset, depth + 1)),
                            2 | 9 => {
                                materialize_file(
                                    &image,
                                    inode_block,
                                    entry_offset,
                                    &child,
                                    &mut tally,
                                    &mut inventory,
                                )?;
                            }
                            3 | 10 => inventory.skipped.push(Skipped {
                                path: child,
                                observed: "symbolic_link",
                                reason: "SYMLINK_NOT_FOLLOWED",
                                detail: "image links are recorded and never followed".into(),
                            }),
                            4..=7 | 11..=14 => inventory.skipped.push(Skipped {
                                path: child,
                                observed: "special_file",
                                reason: "EXCLUDED_DIRECTORY",
                                detail: "devices, sockets and pipes are not application material"
                                    .into(),
                            }),
                            other => {
                                return Err(ExtractError::Invalid(format!(
                                    "squashfs directory entry type {other} is not one this extractor knows"
                                )))
                            }
                        }
                    }
                }
            }
            Inode::File { .. } => {
                materialize_file(&image, block, offset, &path, &mut tally, &mut inventory)?;
            }
            Inode::Link => inventory.skipped.push(Skipped {
                path,
                observed: "symbolic_link",
                reason: "SYMLINK_NOT_FOLLOWED",
                detail: "image links are recorded and never followed".into(),
            }),
            Inode::Special(what) => inventory.skipped.push(Skipped {
                path,
                observed: "special_file",
                reason: "EXCLUDED_DIRECTORY",
                detail: format!("{what} is not application material"),
            }),
        }
    }
    Ok(inventory)
}

/// Assembles one regular file from its data blocks (and, when the inode
/// names one, the fragment holding its tail) and admits it to the inventory.
fn materialize_file(
    image: &Image<'_>,
    block: u32,
    offset: u16,
    path: &str,
    tally: &mut Tally<'_>,
    inventory: &mut Inventory,
) -> Result<(), ExtractError> {
    let Inode::File {
        start_block,
        fragment,
        block_offset,
        file_size,
        block_list,
    } = parse_inode(image, block, offset)?
    else {
        return Err(ExtractError::Invalid(format!(
            "squashfs directory entry {path} is not the file its table says"
        )));
    };
    tally.admit(path, file_size)?;
    let block_size = u64::from(image.superblock.block_size);
    let mut bytes = Vec::with_capacity(file_size as usize);
    let mut at = DATA_START + u64::from(start_block) * block_size;
    let full = file_size / block_size;
    for (index, entry) in block_list.iter().enumerate().take(full as usize) {
        let stored = entry & 0x00FF_FFFF;
        let compressed = entry & 0x0100_0000 == 0;
        let chunk = image.data_block(at, stored, compressed, block_size as usize, path)?;
        if chunk.len() != block_size as usize {
            return Err(ExtractError::Invalid(format!(
                "squashfs data block {index} of {path} inflates to {} bytes, not the block size",
                chunk.len()
            )));
        }
        bytes.extend_from_slice(&chunk);
        at += u64::from(stored);
    }
    let tail = (file_size % block_size) as usize;
    if tail > 0 {
        if fragment == NO_FRAGMENT {
            let entry = block_list.get(full as usize).copied().ok_or_else(|| {
                ExtractError::Invalid(format!(
                    "squashfs file {path} names no block for its final {tail} bytes"
                ))
            })?;
            let stored = entry & 0x00FF_FFFF;
            let compressed = entry & 0x0100_0000 == 0;
            let chunk = image.data_block(at, stored, compressed, tail, path)?;
            if chunk.len() != tail {
                return Err(ExtractError::Invalid(format!(
                    "squashfs final block of {path} inflates to {} bytes, not the {tail} its size claims",
                    chunk.len()
                )));
            }
            bytes.extend_from_slice(&chunk);
        } else {
            let (start, entry_size) = image.fragment(fragment)?;
            let stored = entry_size & 0x00FF_FFFF;
            let compressed = entry_size & 0x0100_0000 == 0;
            let chunk = image.data_block(
                start,
                stored,
                compressed,
                image.superblock.block_size as usize,
                path,
            )?;
            let from = block_offset as usize;
            if from + tail > chunk.len() {
                return Err(ExtractError::Invalid(format!(
                    "squashfs fragment of {path} is smaller than its tail claims"
                )));
            }
            bytes.extend_from_slice(&chunk[from..from + tail]);
        }
    }
    if bytes.len() as u64 != file_size {
        return Err(ExtractError::Invalid(format!(
            "squashfs file {path} assembled to {} bytes, not the {file_size} its inode claims",
            bytes.len()
        )));
    }
    inventory.files.push(Material {
        path: path.to_string(),
        bytes,
    });
    Ok(())
}
