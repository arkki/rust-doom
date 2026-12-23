//! WAD container, lump directory and classic DOOM data parsers.
//!
//! Reads classic IWAD/PWAD files: header and lump directory, reverse-order
//! lookup across multiple files, and field-by-field parsers for map lumps,
//! textures, patches, palettes and colormaps. All reads are bounds-checked;
//! malformed input is an error, never a panic (ADR 0001, decisions 6 and 11).

#![forbid(unsafe_code)]

pub use patch::{Patch, PatchRun, parse_patch};
pub use writer::WadWriter;

pub mod genmidi;
pub mod map;
pub mod patch;
pub mod writer;

use std::fmt;

/// Failure modes of WAD and lump reading. Errors carry enough context to name
/// the offending lump or byte offset (ADR 0001, decision 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WadError {
    /// A read ran past the end of the available bytes. `offset` is the
    /// position where the read started; `needed` is how many more bytes it
    /// wanted. The reader position is unchanged after this error.
    UnexpectedEof { offset: usize, needed: usize },
    /// The WAD identification is neither `IWAD` nor `PWAD`.
    UnsupportedMagic(String),
    /// The lump directory does not lie inside the file: `offset` is the
    /// directory start, `entries` the claimed lump count.
    DirectoryOutOfRange { offset: usize, entries: usize },
    /// No lump with this name exists.
    LumpNotFound { name: String },
    /// The lump's payload range extends beyond the end of the file.
    LumpOutOfRange { name: String },
    /// Record-based lump data does not hold a whole number of records:
    /// `record_size` is the fixed record width, `data_len` the actual byte
    /// count.
    TruncatedRecordData { record_size: usize, data_len: usize },
    /// The BLOCKMAP offset table or its claimed block lists extend beyond
    /// the lump: `needed` bytes required, `data_len` available.
    BlockmapOutOfRange { needed: usize, data_len: usize },
    /// A BLOCKMAP block's line list never stores its `0xFFFF` terminator.
    BlockmapUnterminated { block: usize },
    /// A texture definition offset points outside the texture lump.
    TextureOffsetOutOfRange {
        index: usize,
        offset: usize,
        data_len: usize,
    },
    /// A patch column's data offset points outside the patch.
    PatchColumnOutOfRange {
        column: usize,
        offset: usize,
        data_len: usize,
    },
    /// A patch has non-positive width or height.
    InvalidPatchDimensions { width: i16, height: i16 },
    /// A lump name is longer than eight bytes or has non-printable bytes.
    InvalidLumpName { name: String },
}

impl fmt::Display for WadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WadError::UnexpectedEof { offset, needed } => {
                write!(
                    f,
                    "unexpected end of data at byte {offset} (needed {needed} more)"
                )
            }
            WadError::UnsupportedMagic(magic) => write!(
                f,
                "not a WAD file: unknown identification {magic:?} (expected IWAD or PWAD)"
            ),
            WadError::DirectoryOutOfRange { offset, entries } => write!(
                f,
                "lump directory ({entries} entries) starting at byte {offset} lies \
                 outside the file"
            ),
            WadError::LumpNotFound { name } => write!(f, "no lump named {name:?}"),
            WadError::LumpOutOfRange { name } => {
                write!(f, "lump {name:?} extends beyond the end of its WAD file")
            }
            WadError::TruncatedRecordData {
                record_size,
                data_len,
            } => write!(
                f,
                "record data of {data_len} bytes is not a multiple of the \
                 {record_size}-byte record size"
            ),
            WadError::BlockmapOutOfRange { needed, data_len } => write!(
                f,
                "BLOCKMAP needs {needed} bytes but the lump holds only {data_len}"
            ),
            WadError::BlockmapUnterminated { block } => {
                write!(f, "BLOCKMAP block {block} has no 0xFFFF terminator")
            }
            WadError::TextureOffsetOutOfRange {
                index,
                offset,
                data_len,
            } => write!(
                f,
                "texture {index} definition offset {offset} lies outside the \
                 {data_len}-byte texture lump"
            ),
            WadError::PatchColumnOutOfRange {
                column,
                offset,
                data_len,
            } => write!(
                f,
                "patch column {column} data offset {offset} lies outside the \
                 {data_len}-byte patch"
            ),
            WadError::InvalidPatchDimensions { width, height } => {
                write!(f, "patch dimensions {width}x{height} are not positive")
            }
            WadError::InvalidLumpName { name } => write!(
                f,
                "lump name {name:?} is longer than eight bytes or has \
                 non-printable bytes"
            ),
        }
    }
}

impl std::error::Error for WadError {}

/// One 256-entry palette: 768 bytes of RGB triples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    rgb: Vec<[u8; 3]>,
}

impl Palette {
    /// Parses one palette from exactly 768 bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Palette, WadError> {
        if data.len() < 768 {
            return Err(WadError::UnexpectedEof {
                offset: 0,
                needed: 768,
            });
        }
        if !data.len().is_multiple_of(768) {
            return Err(WadError::TruncatedRecordData {
                record_size: 768,
                data_len: data.len(),
            });
        }
        let mut rgb = Vec::with_capacity(256);
        for triple in data[0..768].as_chunks::<3>().0 {
            rgb.push(*triple);
        }
        Ok(Palette { rgb })
    }

    /// The RGB triple at this palette index.
    pub fn rgb(&self, index: u8) -> (u8, u8, u8) {
        let [r, g, b] = self.rgb[index as usize];
        (r, g, b)
    }

    /// Number of entries; always 256.
    pub fn len(&self) -> usize {
        self.rgb.len()
    }

    /// The palette is always fully populated.
    pub fn is_empty(&self) -> bool {
        false
    }
}

/// A `PLAYPAL` lump: 14 palettes, one per light-level family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteSet {
    palettes: Vec<Palette>,
}

impl PaletteSet {
    /// Parses a full `PLAYPAL` lump of 14 palettes.
    pub fn from_playpal(data: &[u8]) -> Result<PaletteSet, WadError> {
        if !data.len().is_multiple_of(768) {
            return Err(WadError::TruncatedRecordData {
                record_size: 768,
                data_len: data.len(),
            });
        }
        let palettes = data
            .as_chunks::<768>()
            .0
            .iter()
            .map(|chunk| Palette::from_bytes(chunk.as_slice()))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PaletteSet { palettes })
    }

    /// The palette at this light-level family index.
    pub fn palette(&self, index: usize) -> &Palette {
        &self.palettes[index]
    }

    /// Number of palettes; 14 for a standard PLAYPAL.
    pub fn len(&self) -> usize {
        self.palettes.len()
    }

    /// A standard PLAYPAL is never empty.
    pub fn is_empty(&self) -> bool {
        false
    }
}

/// A `COLORMAP` lump: 34 light levels of 256-entry index mappings, level 0
/// being full brightness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colormap {
    levels: Vec<[u8; 256]>,
}

impl Colormap {
    /// Parses a full `COLORMAP` lump.
    pub fn from_bytes(data: &[u8]) -> Result<Colormap, WadError> {
        if !data.len().is_multiple_of(256) {
            return Err(WadError::TruncatedRecordData {
                record_size: 256,
                data_len: data.len(),
            });
        }
        let levels = data
            .as_chunks::<256>()
            .0
            .iter()
            .map(|level| {
                let mut out = [0u8; 256];
                out.copy_from_slice(level);
                out
            })
            .collect();
        Ok(Colormap { levels })
    }

    /// Number of light levels; 34 for a standard COLORMAP.
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    /// A standard COLORMAP is never empty.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Maps a palette index through one light level.
    pub fn lookup(&self, level: usize, index: u8) -> u8 {
        self.levels[level][index as usize]
    }
}

/// Bounds-checked little-endian reader over a byte slice.
///
/// Every read validates the range first; a failed read returns an error and
/// leaves the position unchanged, so behaviour after any error stays
/// deterministic.
pub struct LeReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> LeReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        LeReader { buf, pos: 0 }
    }

    /// Number of bytes consumed so far.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Number of bytes left before the end of the slice.
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn need(&self, n: usize) -> Result<(), WadError> {
        if self.remaining() >= n {
            Ok(())
        } else {
            Err(WadError::UnexpectedEof {
                offset: self.pos,
                needed: n,
            })
        }
    }

    pub fn read_u8(&mut self) -> Result<u8, WadError> {
        self.need(1)?;
        let v = self.buf[self.pos];
        self.pos += 1;
        Ok(v)
    }

    pub fn read_u16(&mut self) -> Result<u16, WadError> {
        self.need(2)?;
        let v = u16::from_le_bytes([self.buf[self.pos], self.buf[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    pub fn read_u32(&mut self) -> Result<u32, WadError> {
        self.need(4)?;
        let v = u32::from_le_bytes([
            self.buf[self.pos],
            self.buf[self.pos + 1],
            self.buf[self.pos + 2],
            self.buf[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    pub fn read_i16(&mut self) -> Result<i16, WadError> {
        Ok(self.read_u16()? as i16)
    }

    pub fn read_i32(&mut self) -> Result<i32, WadError> {
        Ok(self.read_u32()? as i32)
    }

    /// Returns the next `n` bytes and advances past them.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], WadError> {
        self.need(n)?;
        let v = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(v)
    }

    /// Advances `n` bytes without reading them.
    pub fn skip(&mut self, n: usize) -> Result<(), WadError> {
        self.need(n)?;
        self.pos += n;
        Ok(())
    }
}

/// One entry of a WAD lump directory.
///
/// Names are stored as raw eight bytes, exactly as in the file: real WADs
/// use arbitrary bytes, so no validation or UTF-8 conversion happens here
/// (decision recorded in the design doc M2 level-build item). Display is
/// lossy; comparison is case-insensitive like the original
/// `W_CheckNumForName`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LumpInfo {
    name: [u8; 8],
    offset: u32,
    size: u32,
}

impl LumpInfo {
    /// Raw eight-byte name as stored.
    pub fn name(&self) -> &[u8; 8] {
        &self.name
    }

    /// The name as printable text, lossy for non-UTF8 bytes.
    pub fn name_str(&self) -> String {
        let end = self
            .name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.name.len());
        String::from_utf8_lossy(&self.name[..end]).into_owned()
    }

    /// Case-insensitive match against a wanted name, uppercasing both
    /// sides like the original engine.
    pub fn name_eq(&self, wanted: &[u8; 8]) -> bool {
        self.name.eq_ignore_ascii_case(wanted)
    }

    /// Byte offset of the lump payload within its WAD file.
    pub fn offset(&self) -> u32 {
        self.offset
    }

    /// Lump payload size in bytes.
    pub fn size(&self) -> u32 {
        self.size
    }
}

/// Converts a text name to the eight-byte stored form: uppercased and
/// truncated or null-padded, like the original engine's lump names.
pub fn lump_name(name: &str) -> [u8; 8] {
    let mut stored = [0u8; 8];
    for (slot, byte) in stored.iter_mut().zip(name.bytes().take(8)) {
        *slot = byte.to_ascii_uppercase();
    }
    stored
}

/// A parsed WAD file: header, lump directory and payload bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WadArchive {
    data: Vec<u8>,
    lumps: Vec<LumpInfo>,
}

impl WadArchive {
    /// Parses a WAD image from bytes: header magic, lump count and directory
    /// location are validated before the directory is read.
    pub fn from_bytes(data: &[u8]) -> Result<WadArchive, WadError> {
        if data.len() < 12 {
            return Err(WadError::UnexpectedEof {
                offset: 0,
                needed: 12,
            });
        }
        let magic_bytes = &data[0..4];
        if magic_bytes != b"IWAD" && magic_bytes != b"PWAD" {
            return Err(WadError::UnsupportedMagic(
                String::from_utf8_lossy(magic_bytes).into_owned(),
            ));
        }
        let numlumps = u32::from_le_bytes(data[4..8].try_into().expect("4 bytes"));
        let tableofs = u32::from_le_bytes(data[8..12].try_into().expect("4 bytes"));

        let dir_len = (numlumps as usize)
            .checked_mul(16)
            .expect("lump count overflow is rejected below by the range check");
        let dir_end = (tableofs as usize)
            .checked_add(dir_len)
            .expect("directory end overflow");
        if dir_end > data.len() {
            return Err(WadError::DirectoryOutOfRange {
                offset: tableofs as usize,
                entries: numlumps as usize,
            });
        }

        let mut lumps = Vec::with_capacity(numlumps as usize);
        let mut r = LeReader::new(&data[tableofs as usize..dir_end]);
        for _ in 0..numlumps {
            let offset = r.read_u32()?;
            let size = r.read_u32()?;
            let name = r.take(8)?;
            lumps.push(LumpInfo {
                name: name.try_into().expect("8 bytes taken"),
                offset,
                size,
            });
        }

        Ok(WadArchive {
            data: data.to_vec(),
            lumps,
        })
    }

    /// The lump directory, in file order.
    pub fn lumps(&self) -> &[LumpInfo] {
        &self.lumps
    }

    /// Returns the payload bytes of the lump with this name, or an error
    /// naming the lump. Lookup is case-insensitive, like the original
    /// `W_CheckNumForName`. Lumps whose stored range falls outside the
    /// file are rejected at access time, not at load time, matching the
    /// lenient behaviour of the original loader.
    pub fn lump_data(&self, name: &str) -> Result<&[u8], WadError> {
        let wanted = lump_name(name);
        let Some(info) = self.lumps.iter().find(|l| l.name_eq(&wanted)) else {
            return Err(WadError::LumpNotFound {
                name: name.to_string(),
            });
        };
        let start = info.offset as usize;
        let end = start
            .checked_add(info.size as usize)
            .expect("lump end overflow");
        if end > self.data.len() {
            return Err(WadError::LumpOutOfRange {
                name: name.to_string(),
            });
        }
        Ok(&self.data[start..end])
    }
}

/// One or more WAD files searched as a set, in load order.
///
/// Lumps are looked up from the last file backwards, so a later file
/// overrides earlier lumps — how custom content replaces stock content
/// (ADR 0001, decision 6).
pub struct WadSet {
    archives: Vec<WadArchive>,
}

impl WadSet {
    /// Builds a set from archives given in load order (first file first).
    pub fn from_archives(archives: Vec<WadArchive>) -> Result<WadSet, WadError> {
        Ok(WadSet { archives })
    }

    /// Returns the payload of the first lump with this name, searching from
    /// the last loaded file backwards.
    pub fn lump_data(&self, name: &str) -> Result<&[u8], WadError> {
        for archive in self.archives.iter().rev() {
            match archive.lump_data(name) {
                Ok(data) => return Ok(data),
                Err(WadError::LumpNotFound { name: _ }) => continue,
                Err(other) => return Err(other),
            }
        }
        Err(WadError::LumpNotFound {
            name: name.to_string(),
        })
    }

    /// Returns the payload of the first lump matching an eight-byte name,
    /// the form texture and patch references use.
    pub fn lump_data_by_name(&self, name: &[u8; 8]) -> Result<&[u8], WadError> {
        let text = String::from_utf8_lossy(name);
        let end = text.find('\0').unwrap_or(text.len());
        self.lump_data(&text[..end])
    }
}
