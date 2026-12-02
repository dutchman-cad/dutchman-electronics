#![cfg(feature = "kicad")]
use board_model::InputFormat;
use skrifa::{
    instance::{LocationRef, Size},
    outline::{Engine, HintingInstance, HintingOptions, OutlinePen, Target},
    FontRef, MetadataProvider,
};

#[derive(Default, Debug)]
struct Pen(Vec<(f32, f32)>);
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push((x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push((x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.extend([(x1, y1), (x, y)]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.extend([(x1, y1), (x2, y2), (x, y)]);
    }
    fn close(&mut self) {}
}
#[test]
fn nominal_smooth_hinting_matches_kicads_measured_glyph_boxes(
) -> Result<(), Box<dyn std::error::Error>> {
    let board = kicad_pcb::KiCad.read(include_bytes!(
        "../../kicad-pcb/tests/boards/embedded-font.kicad_pcb"
    ))?;
    let font = board
        .fonts
        .iter()
        .find(|f| !f.bold && !f.italic)
        .ok_or("regular face missing")?;
    let face = FontRef::new(&font.data)?;
    let outlines = face.outline_glyphs();
    let instance = HintingInstance::new(
        &outlines,
        Size::new(358.0),
        LocationRef::default(),
        HintingOptions {
            engine: Engine::Interpreter,
            target: Target::default(),
        },
    )?;
    // Derived from the seven-size KiCad box sweep; see the probe measurements document.
    for (c, expected) in [
        ('l', [27.96875, 0.0, 180.75, 272.0]),
        ('H', [23.953125, 0.0, 191.59375, 261.0]),
        ('o', [23.953125, -5.0, 191.59375, 201.0]),
        ('x', [13.28125, 0.0, 202.25, 196.0]),
        ('.', [85.484375, 0.0, 129.53125, 53.0]),
    ] {
        let gid = face.charmap().map(c).ok_or("missing glyph")?;
        let glyph = outlines.get(gid).ok_or("missing outline")?;
        let mut pen = Pen::default();
        glyph.draw(&instance, &mut pen)?;
        let actual = pen.0.iter().fold(
            [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ],
            |[l, b, r, t], &(x, y)| [l.min(x), b.min(y), r.max(x), t.max(y)],
        );
        for (a, b) in actual.into_iter().zip(expected) {
            assert!(
                (a - b).abs() < 0.0001,
                "{c}: {actual:?} against {expected:?}"
            );
        }
    }
    Ok(())
}
