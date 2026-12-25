//! Makes the packed library of MilkDrop presets that comes with the app:
//!
//!     cargo run --release --example milk_pack -- FOLDER OUT [LEAVE-OUT]
//!
//! FOLDER is an unpacked "Cream of the Crop"
//! (github.com/projectM-visualizer/presets-cream-of-the-crop), OUT the file to
//! write: `crates/app/assets/milk/library.pack`. LEAVE-OUT is a text file with
//! a preset on each line, as its path inside FOLDER (or its file name alone,
//! for all of that name); lines that start with `#` are notes.
//!
//! Also left out: copies of another preset, what isn't a preset, and the
//! pack's folder of transitions, which only turn the picture black.
//!
//! `Ocean` isn't from that collection: a folder of presets with water in them,
//! put beside the others by hand (THIRD_PARTY.md says where they are from).
use spotidwid_core::milk::pack::{pack, Source};
use spotidwid_core::milk::{Program, Pack, Preset};
use std::collections::HashSet;
use std::path::Path;

const TRANSITIONS: &str = "! Transition";
/// Picked by hand, with some that are on their own shelves too.
const PICKED: &str = "Ocean/";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(folder), Some(out)) = (args.first(), args.get(1)) else { panic!("milk_pack FOLDER OUT [LEAVE-OUT]") };
    let list = args.get(2).map(|path| std::fs::read_to_string(path).expect("the leave-out list reads")).unwrap_or_default();
    let leave: HashSet<String> = list.lines().map(|line| line.trim().trim_start_matches("./").replace('\\', "/")).filter(|line| !line.is_empty() && !line.starts_with('#')).collect();

    let mut files = Vec::new();
    look(Path::new(folder), "", &mut files);
    files.sort();
    let (mut presets, mut known, mut used) = (Vec::new(), HashSet::new(), HashSet::new());
    let [mut left, mut copies, mut refused, mut poorer] = [0; 4];
    for path in files {
        let (inside, file) = path.rsplit_once('/').unwrap_or(("Other", &path));
        if let Some(line) = [path.as_str(), file].into_iter().find_map(|name| leave.get(name)) {
            used.insert(line);
            left += 1;
            continue;
        }
        let text = std::fs::read(Path::new(folder).join(&path)).expect("the preset reads");
        // The ends of the lines and empty lines don't make another preset.
        let bare: Vec<u8> = text.split(|b| *b == b'\n').map(|line| line.trim_ascii_end()).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(&b'\n');
        let preset = Preset::read(&text);
        // One whose shaders want picture files, can't be read or are too much for a graphics card wouldn't look as it should.
        let whole = |p: &Preset| !p.has_shaders() || Program::new(p).is_ok_and(|program| program.cost() <= Program::MOST);
        if preset.is_none() {
            println!("not a preset: {path}");
            refused += 1;
        } else if !preset.as_ref().is_some_and(whole) {
            poorer += 1;
        } else if !path.starts_with(PICKED) && !known.insert(bare) {
            println!("a copy: {path}");
            copies += 1;
        } else {
            presets.push(Source { folder: inside.into(), name: file[..file.len() - 5].into(), text });
        }
    }
    for line in leave.iter().filter(|line| !used.contains(line)) {
        println!("in the leave-out list, but not there: {line}");
    }
    let count = presets.len();
    let sources: Vec<_> = presets.iter().map(|p| (p.folder.clone(), p.name.clone(), p.text.clone())).collect();
    let file: &'static [u8] = pack(presets).expect("it packs").leak();
    // Read once more, all of it.
    let opened = Pack::open(file).expect("the pack opens");
    assert_eq!(opened.len(), count);
    let places: std::collections::HashMap<_, _> = (0..count).map(|i| ((opened.folder(i), opened.name(i)), i)).collect();
    for (folder, name, text) in &sources {
        assert!(opened.read(places[&(folder.as_str(), name.as_str())]).as_ref() == Some(text), "{folder}/{name} came out otherwise");
    }
    std::fs::write(out, file).expect("the pack is written");
    println!("{count} presets, {:.1} MB ({left} left out as asked, {copies} copies, {refused} no presets, {poorer} that wouldn't look as they should)", file.len() as f64 / 1e6);
}

/// The presets in `folder`, as paths with `/` that start with `at`.
fn look(folder: &Path, at: &str, found: &mut Vec<String>) {
    for file in std::fs::read_dir(folder).expect("the folder opens").flatten() {
        let name = file.file_name().into_string().expect("a name in Unicode");
        let kind = file.file_type().expect("a file or a folder");
        if kind.is_dir() && name != TRANSITIONS {
            look(&file.path(), &format!("{at}{name}/"), found);
        } else if kind.is_file() && name.to_lowercase().ends_with(".milk") {
            found.push(format!("{at}{name}"));
        }
    }
}
