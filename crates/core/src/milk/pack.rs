//! Many presets in one file. An index comes first, then the presets in blocks
//! compressed one by one: opening a preset unpacks its block, about a quarter
//! of a megabyte, and nothing else.
//!
//! The file: `MILKPACK`, the length of the compressed index as four bytes, the
//! index, the blocks. The index is lines of text: `/Dancer/Blobby` is the
//! folder of the presets after it, `=1234` starts a block that takes 1234
//! bytes, and `567 Geiss - Bipolar` is a preset of 567 bytes.
//! `examples/milk_pack.rs` makes one.
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use std::io::{Read, Write};
use std::ops::Range;

const MAGIC: &[u8; 8] = b"MILKPACK";
/// How much goes into a block, unless a single preset is larger. More make a
/// smaller file, and take longer to open.
const BLOCK: usize = 256 << 10;

/// A preset to be packed.
pub struct Source {
    /// Folders are divided by `/`.
    pub folder: String,
    pub name: String,
    pub text: Vec<u8>,
}

/// Where a preset is.
struct Place {
    /// Its name in the index.
    name: Range<u32>,
    folder: u16,
    /// Where its block starts and ends in the file, and the preset in that.
    block: Range<u32>,
    inside: Range<u32>,
}

/// An opened pack: its index. The presets stay where they are.
pub struct Pack {
    file: &'static [u8],
    index: String,
    folders: Vec<Range<u32>>,
    presets: Vec<Place>,
}

impl Pack {
    /// None if it isn't one.
    pub fn open(file: &'static [u8]) -> Option<Self> {
        let rest = file.strip_prefix(MAGIC)?;
        let (length, rest) = rest.split_first_chunk::<4>()?;
        let length = u32::from_le_bytes(*length) as usize;
        let mut index = String::new();
        DeflateDecoder::new(rest.get(..length)?).read_to_string(&mut index).ok()?;

        let (mut folders, mut presets) = (Vec::new(), Vec::new());
        let start = (MAGIC.len() + 4 + length) as u32;
        let (mut block, mut inside, mut at) = (start..start, 0, 0);
        for line in index.split_terminator('\n') {
            let end = at + line.len() as u32;
            if line.starts_with('/') {
                folders.push(at + 1..end);
            } else if let Some(size) = line.strip_prefix('=') {
                (block, inside) = (block.end..block.end.checked_add(size.parse().ok()?)?, 0);
            } else {
                let (size, name) = line.split_once(' ')?;
                let next = size.parse::<u32>().ok()?.checked_add(inside)?;
                presets.push(Place { name: end - name.len() as u32..end, folder: folders.len().checked_sub(1)? as u16, block: block.clone(), inside: inside..next });
                inside = next;
            }
            at = end + 1;
        }
        (block.end as usize <= file.len()).then_some(Self { file, index, folders, presets })
    }

    pub fn len(&self) -> usize {
        self.presets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.presets.is_empty()
    }

    fn slice(&self, range: &Range<u32>) -> &str {
        &self.index[range.start as usize..range.end as usize]
    }

    pub fn name(&self, preset: usize) -> &str {
        self.slice(&self.presets[preset].name)
    }

    /// The folder it was in, such as `Dancer/Blobby`.
    pub fn folder(&self, preset: usize) -> &str {
        self.slice(&self.folders[self.presets[preset].folder as usize])
    }

    /// The first folder of the way to it: what kind of preset it is.
    pub fn theme(&self, preset: usize) -> &str {
        theme(self.folder(preset))
    }

    /// Every theme there is, in order.
    pub fn themes(&self) -> Vec<&str> {
        let mut themes: Vec<_> = self.folders.iter().map(|folder| theme(self.slice(folder))).collect();
        themes.dedup();
        themes
    }

    pub fn find(&self, folder: &str, name: &str) -> Option<usize> {
        (0..self.len()).find(|i| self.name(*i) == name && self.folder(*i) == folder)
    }

    /// What is in its file.
    pub fn read(&self, preset: usize) -> Option<Vec<u8>> {
        let place = self.presets.get(preset)?;
        let mut unpacked = DeflateDecoder::new(self.file.get(place.block.start as usize..place.block.end as usize)?);
        std::io::copy(&mut unpacked.by_ref().take(place.inside.start.into()), &mut std::io::sink()).ok()?;
        let mut text = vec![0; place.inside.len()];
        unpacked.read_exact(&mut text).ok()?;
        Some(text)
    }
}

fn theme(folder: &str) -> &str {
    folder.split('/').next().unwrap_or(folder)
}

/// Makes the file. The presets come in the order of their folders and names,
/// where neighbours have much in common.
pub fn pack(mut presets: Vec<Source>) -> std::io::Result<Vec<u8>> {
    presets.sort_by_cached_key(|preset| (preset.folder.clone(), preset.name.to_lowercase(), preset.name.clone()));
    let (mut index, mut blocks) = (String::new(), Vec::new());
    let (mut folder, mut rest) = (None, &presets[..]);
    while !rest.is_empty() {
        let mut size = 0;
        let count = rest.iter().take_while(|preset| {
            size += preset.text.len();
            size <= BLOCK
        });
        let (block, after) = rest.split_at(count.count().max(1));
        let mut packed = DeflateEncoder::new(Vec::new(), Compression::best());
        let mut lines = String::new();
        for preset in block {
            if folder != Some(&preset.folder) {
                lines += &format!("/{}\n", preset.folder);
                folder = Some(&preset.folder);
            }
            lines += &format!("{} {}\n", preset.text.len(), preset.name);
            packed.write_all(&preset.text)?;
        }
        let packed = packed.finish()?;
        index += &format!("={}\n{lines}", packed.len());
        blocks.extend(packed);
        rest = after;
    }
    let mut packed = DeflateEncoder::new(Vec::new(), Compression::best());
    packed.write_all(index.as_bytes())?;
    let index = packed.finish()?;
    Ok([MAGIC, &(index.len() as u32).to_le_bytes()[..], &index, &blocks].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_gives_back_what_went_into_it() {
        let source = |folder: &str, name: &str, size: usize| Source { folder: folder.into(), name: name.into(), text: name.bytes().cycle().take(size).collect() };
        // More than a block's worth, one larger than a block, and one of nothing.
        let mut all = vec![source("Waves/Wire", "Geiss - Größe", 40), source("Dancer", "= / 12", 7), source("Dancer/Blobby", "large", BLOCK + 9), source("Waves", "none", 0)];
        all.extend((0..20).map(|i| source("Dancer/Blobby", &format!("{i}"), BLOCK / 6)));
        let copies: Vec<_> = all.iter().map(|s| (s.folder.clone(), s.name.clone(), s.text.clone())).collect();
        let file: &'static [u8] = pack(all).unwrap().leak();
        let opened = Pack::open(file).unwrap();
        assert_eq!((opened.len(), opened.themes()), (24, vec!["Dancer", "Waves"]));
        for (folder, name, text) in copies {
            let i = opened.find(&folder, &name).unwrap();
            assert!(opened.read(i).unwrap() == text && opened.theme(i) == folder.split('/').next().unwrap(), "{name}");
        }
        assert!(opened.find("Waves", "large").is_none() && opened.read(24).is_none());
        assert!(Pack::open(&file[..file.len() - 1]).is_none() && Pack::open(b"MILKPACK").is_none() && Pack::open(b"").is_none());
    }
}
