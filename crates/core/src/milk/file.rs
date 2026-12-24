//! Reading `.milk` files: what a MilkDrop preset is made of.
//!
//! They look like old Windows settings files (`zoom=1.01`), with the code cut
//! into numbered lines (`per_frame_1=…`, `per_frame_2=…`). MilkDrop 1 and 2 use
//! the same names. MilkDrop 2 added pixel shaders a preset brings along; `shader`
//! makes sense of those.
use std::collections::HashMap;

/// A name in the file, the variable that code knows it by, and what it is when
/// the file doesn't say. Code can't see the ones with an `@`.
pub type Setting = (&'static str, &'static str, f64);

/// The whole picture. The first ten say how the last picture moves; code for
/// single corners of the grid can change those.
pub const PICTURE: [Setting; 67] = [
    ("zoom", "zoom", 1.0), ("fzoomexponent", "zoomexp", 1.0), ("rot", "rot", 0.0), ("warp", "warp", 1.0), ("cx", "cx", 0.5), ("cy", "cy", 0.5),
    ("dx", "dx", 0.0), ("dy", "dy", 0.0), ("sx", "sx", 1.0), ("sy", "sy", 1.0),
    ("fdecay", "decay", 0.98), ("fgammaadj", "gamma", 2.0), ("fvideoechozoom", "echo_zoom", 2.0), ("fvideoechoalpha", "echo_alpha", 0.0), ("nvideoechoorientation", "echo_orient", 0.0),
    ("btexwrap", "wrap", 1.0), ("bdarkencenter", "darken_center", 0.0), ("bbrighten", "brighten", 0.0), ("bdarken", "darken", 0.0), ("bsolarize", "solarize", 0.0), ("binvert", "invert", 0.0),
    ("nwavemode", "wave_mode", 0.0), ("fwavealpha", "wave_a", 0.8), ("wave_r", "wave_r", 1.0), ("wave_g", "wave_g", 1.0), ("wave_b", "wave_b", 1.0), ("wave_x", "wave_x", 0.5), ("wave_y", "wave_y", 0.5),
    ("fwaveparam", "wave_mystery", 0.0), ("bwavedots", "wave_usedots", 0.0), ("bwavethick", "wave_thick", 0.0), ("badditivewaves", "wave_additive", 0.0), ("bmaximizewavecolor", "wave_brighten", 1.0),
    ("ob_size", "ob_size", 0.01), ("ob_r", "ob_r", 0.0), ("ob_g", "ob_g", 0.0), ("ob_b", "ob_b", 0.0), ("ob_a", "ob_a", 0.0),
    ("ib_size", "ib_size", 0.01), ("ib_r", "ib_r", 0.25), ("ib_g", "ib_g", 0.25), ("ib_b", "ib_b", 0.25), ("ib_a", "ib_a", 0.0),
    ("nmotionvectorsx", "mv_x", 12.0), ("nmotionvectorsy", "mv_y", 9.0), ("mv_dx", "mv_dx", 0.0), ("mv_dy", "mv_dy", 0.0), ("mv_l", "mv_l", 0.9),
    ("mv_r", "mv_r", 1.0), ("mv_g", "mv_g", 1.0), ("mv_b", "mv_b", 1.0), ("mv_a", "mv_a", 0.0),
    ("fwavescale", "@wave_scale", 1.0), ("fwavesmoothing", "@wave_smoothing", 0.75), ("bmodwavealphabyvolume", "@by_volume", 0.0), ("fmodwavealphastart", "@quiet", 0.75), ("fmodwavealphaend", "@loud", 0.95),
    ("fwarpanimspeed", "@warp_speed", 1.0), ("fwarpscale", "@warp_scale", 1.0), ("fshader", "@shade", 0.0),
    ("b1n", "blur1_min", 0.0), ("b2n", "blur2_min", 0.0), ("b3n", "blur3_min", 0.0), ("b1x", "blur1_max", 1.0), ("b2x", "blur2_max", 1.0), ("b3x", "blur3_max", 1.0), ("b1ed", "blur1_edge_darken", 0.25),
];

/// A wave of the preset's own, in the order `show` reads them.
pub const WAVE: [Setting; 12] = [
    ("r", "r", 1.0), ("g", "g", 1.0), ("b", "b", 1.0), ("a", "a", 1.0), ("samples", "samples", 512.0), ("sep", "@sep", 0.0),
    ("bspectrum", "@spectrum", 0.0), ("busedots", "@dots", 0.0), ("bdrawthick", "@thick", 0.0), ("badditive", "@additive", 0.0), ("scaling", "@scaling", 1.0), ("smoothing", "@smoothing", 0.5),
];

/// A shape of the preset's own, in the order `show` reads them.
pub const SHAPE: [Setting; 24] = [
    ("num_inst", "num_inst", 1.0), ("@", "instance", 0.0), ("x", "x", 0.5), ("y", "y", 0.5), ("rad", "rad", 0.1), ("ang", "ang", 0.0), ("tex_ang", "tex_ang", 0.0), ("tex_zoom", "tex_zoom", 1.0),
    ("sides", "sides", 4.0), ("textured", "textured", 0.0), ("additive", "additive", 0.0), ("thickoutline", "thick", 0.0), ("r", "r", 1.0), ("g", "g", 0.0), ("b", "b", 0.0), ("a", "a", 1.0),
    ("r2", "r2", 0.0), ("g2", "g2", 1.0), ("b2", "b2", 0.0), ("a2", "a2", 0.0), ("border_r", "border_r", 1.0), ("border_g", "border_g", 1.0), ("border_b", "border_b", 1.0), ("border_a", "border_a", 0.1),
];

/// The settings and code of the picture, or of one wave or shape.
#[derive(Debug, Clone, Default)]
pub struct Section {
    /// In the order of the table it was read by.
    pub values: Vec<f64>,
    /// Runs once.
    pub init: String,
    /// Runs every frame (a shape's, for every copy of it).
    pub frame: String,
    /// Runs for every corner of the grid, or every point of a wave.
    pub point: String,
}

#[derive(Debug, Clone, Default)]
pub struct Preset {
    pub picture: Section,
    pub waves: Vec<Section>,
    pub shapes: Vec<Section>,
    /// The text of its pixel shaders for bending the last picture and for the
    /// last pass; empty if it has none.
    pub shaders: [String; 2],
}

impl Preset {
    pub fn has_shaders(&self) -> bool {
        self.shaders.iter().any(|text| !text.is_empty())
    }

    /// Whether its shaders want pictures from files, which there are none of. It
    /// runs without them then, so it looks simpler than it should.
    pub fn simplified(&self) -> bool {
        self.shaders.iter().any(|text| super::shader::wants_pictures(text))
    }

    /// Reads what is in a file. None if it isn't a preset.
    pub fn read(file: &[u8]) -> Option<Self> {
        let text = decode(file);
        let mut lines = HashMap::new();
        for line in text.split(['\n', '\r']) {
            if let Some((name, value)) = line.split_once('=') {
                lines.entry(name.trim().to_ascii_lowercase()).or_insert(value);
            }
        }
        let value = |name: String| lines.get(&name).and_then(|value| number(value));
        let code = |name: String| (1..).map_while(|n| lines.get(&format!("{name}{n}")).copied()).collect::<Vec<_>>().join("\n");
        let section = |table: &[Setting], values: String, [init, frame, point]: [String; 3]| Section {
            values: table.iter().map(|(name, _, usual)| value(format!("{values}{name}")).unwrap_or(*usual)).collect(),
            init: code(init),
            frame: code(frame),
            point: code(point),
        };
        let enabled = |kind: &str| (0..16).filter(|i| value(format!("{kind}_{i}_enabled")).is_some_and(|on| on != 0.0)).collect::<Vec<_>>();

        let mut picture = section(&PICTURE, String::new(), ["per_frame_init_".into(), "per_frame_".into(), "per_pixel_".into()]);
        if value("bmotionvectorson".into()).is_some_and(|on| on != 0.0) && !lines.contains_key("mv_a") {
            // How the first versions had it.
            picture.values[PICTURE.iter().position(|(name, ..)| *name == "mv_a")?] = 1.0;
        }
        // Some have lost their first line, `[preset00]`.
        let known = text.to_ascii_lowercase().contains("[preset") || lines.contains_key("per_frame_1") || PICTURE.iter().any(|(name, ..)| lines.contains_key(*name));
        known.then(|| Self {
            picture,
            waves: enabled("wavecode").iter().map(|i| section(&WAVE, format!("wavecode_{i}_"), ["init", "per_frame", "per_point"].map(|part| format!("wave_{i}_{part}")))).collect(),
            shapes: enabled("shapecode").iter().map(|i| section(&SHAPE, format!("shapecode_{i}_"), ["init", "per_frame", "per_point"].map(|part| format!("shape_{i}_{part}")))).collect(),
            shaders: ["warp_", "comp_"].map(|name| code(name.into())),
        })
    }
}

/// Files are plain ASCII, mostly; authors' names come in any old encoding.
fn decode(file: &[u8]) -> String {
    match file {
        [0xFF, 0xFE, wide @ ..] => String::from_utf16_lossy(&wide.as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect::<Vec<_>>()),
        _ => String::from_utf8_lossy(file).into_owned(),
    }
}

/// The number a value starts with; whatever follows it is ignored.
fn number(value: &str) -> Option<f64> {
    let value = value.trim_start();
    let end = value.find(|c: char| !c.is_ascii_digit() && !"+-.eE".contains(c)).unwrap_or(value.len());
    (1..=end).rev().find_map(|end| value[..end].parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(preset: &Preset, name: &str) -> f64 {
        preset.picture.values[PICTURE.iter().position(|(_, known, _)| *known == name).unwrap()]
    }

    #[test]
    fn settings_code_waves_and_shapes_are_found() {
        let file = "MILKDROP_PRESET_VERSION=201\r\n[preset00]\r\nfDecay=0.9700\r\nZOOM = 1.02\r\nnWaveMode=6\r\nper_frame_init_1=a=1;\r\nper_frame_1=zoom=\r\nper_frame_2=1.01;\r\nper_frame_4=lost;\r\nper_pixel_1=`rot=rad;\r\n\
            wavecode_0_enabled=0\r\nwavecode_0_samples=9\r\nwavecode_1_enabled=1\r\nwavecode_1_samples=100\r\nwave_1_init1=t1=2;\r\nwave_1_per_frame1=r=1;\r\nwave_1_per_point1=x=sample;\r\n\
            shapecode_2_enabled=1\r\nshapecode_2_sides=5\r\nshapecode_2_num_inst=3\r\nshape_2_per_frame1=ang=time;\r\n";
        let preset = Preset::read(file.as_bytes()).unwrap();
        assert_eq!(["decay", "zoom", "wave_mode", "gamma"].map(|name| setting(&preset, name)), [0.97, 1.02, 6.0, 2.0]);
        assert_eq!((&*preset.picture.init, &*preset.picture.frame, &*preset.picture.point), ("a=1;", "zoom=\n1.01;", "`rot=rad;"));
        let [wave] = &preset.waves[..] else { panic!("one wave is on") };
        assert_eq!((wave.values[4], &*wave.init, &*wave.frame, &*wave.point), (100.0, "t1=2;", "r=1;", "x=sample;"));
        let [shape] = &preset.shapes[..] else { panic!("one shape is on") };
        assert_eq!((shape.values[0], shape.values[8], &*shape.frame), (3.0, 5.0, "ang=time;"));
        assert!(!preset.simplified());
    }

    #[test]
    fn shaders_are_kept_and_those_that_want_pictures_marked() {
        let preset = Preset::read(b"zoom=1\nwarp_1=`shader_body {\nwarp_2=`ret=tex2D(sampler_fw_main,uv);}\n").unwrap();
        assert_eq!(preset.shaders, ["`shader_body {\n`ret=tex2D(sampler_fw_main,uv);}", ""]);
        assert!(preset.has_shaders() && !preset.simplified());
        let preset = Preset::read(b"zoom=1\ncomp_1=`shader_body {ret=tex2D(sampler_worms,uv);}\n").unwrap();
        assert!(preset.has_shaders() && preset.simplified());
    }

    #[test]
    fn the_first_versions_had_a_switch_for_arrows() {
        assert_eq!(setting(&Preset::read(b"bMotionVectorsOn=1\nzoom=1").unwrap(), "mv_a"), 1.0);
        assert_eq!(setting(&Preset::read(b"bMotionVectorsOn=1\nzoom=1\nmv_a=0.2").unwrap(), "mv_a"), 0.2);
        assert_eq!(setting(&Preset::read(b"zoom=1").unwrap(), "mv_a"), 0.0);
    }

    #[test]
    fn odd_encodings_are_read_and_other_files_are_not() {
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain("zoom=1.5\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(setting(&Preset::read(&wide).unwrap(), "zoom"), 1.5);
        assert_eq!(setting(&Preset::read(b"\xEF\xBB\xBF[preset00]\n// Andr\xE9\nzoom=1.5").unwrap(), "zoom"), 1.5);
        assert_eq!(Preset::read(b"[Preset00]\nshapecode_0_enabled=1").unwrap().shapes.len(), 1);
        for other in [&b""[..], b"\0\x9f\x92\x96=\xff\xfe", b"[Desktop Entry]\nName=Something\n", b"{\"zoom\": 1}"] {
            assert!(Preset::read(other).is_none());
        }
    }

    #[test]
    fn numbers_are_read_as_far_as_they_go() {
        assert_eq!(["1.5", " -.5;", "2e1x", "1.2.3", "7e", "+3"].map(number), [Some(1.5), Some(-0.5), Some(20.0), Some(1.2), Some(7.0), Some(3.0)]);
        assert_eq!(["", "x1", "-", "nan"].map(number), [None; 4]);
    }
}
