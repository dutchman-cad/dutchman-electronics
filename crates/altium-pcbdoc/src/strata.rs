//! The sheets a board is made of, from the top face down (`Board::strata`).
//!
//! They come from the `V9_STACK_LAYERn_…` keys of `/Board6/Data`, in the order of `n`, which
//! `board.rs` and `copper.rs` already use for the thickness and the copper positions. What the
//! other keys mean was worked out from our own CC0 boards in `tests/boards/` and the stacks in
//! their README.txt:
//!
//! - `COPTHICK` is the thickness of a copper layer and `DIELHEIGHT` that of a solder mask or a
//!   dielectric. On `four-layer` they give the nine sheets of README.txt, 1.812 mm in all.
//! - `DIELTYPE` is 3 on both solder masks of every board, 0 on the FR-4, 1 on the core of
//!   `rigid-flex`, and 2 on the prepregs of `four-layer-planes`.
//! - `DIELMATERIAL` is the material: `FR-4` on Dielectric 1, `Core-009` on the core of
//!   `rigid-flex`.
//!   So 1 is read as a core and 2 as a prepreg; 0 says neither.
//! - `DIELLOSSTANGENT` is the loss tangent: `0.020` on the prepregs of `four-layer-planes`.
//! - `DIELCONST` is the dielectric constant, without a unit: `4.800` where README.txt has Dk 4.8.
//! - `LAYERID` is the layer's number (see `layer_number.rs`). It says which copper layer a sheet
//!   is, and which records are overlays, paste, and solder masks. The name is only shown.
//! - The overlays and the paste layers have none of these keys. README.txt gives the overlays no
//!   thickness, and a paste layer is a stencil.
//!
//! A board with several sub-stacks gives the sheets of the one it is read with (`flex.rs`).
//! When one sheet cannot be told, none is given: a stack with a gap would look like a whole one.

use board_model::{Note, Severity, Side, Stratum, StratumKind};

use crate::board::{left_out, Properties, MAX_STACK_LAYERS};
use crate::copper::CopperLayers;
use crate::layer_number::{of_stack_record, overlay_side, paste_side, solder_mask_side};

/// The `DIELTYPE` of a solder mask.
const SOLDER_MASK: &str = "3";
/// The `DIELTYPE` of a core (`rigid-flex`) and of a prepreg (`four-layer-planes`).
const CORE: &str = "1";
const PREPREG: &str = "2";

/// The sheets of sub-stack `stack` (`None` for every stack layer), top to bottom. Empty, with a
/// note, when one of them has no usable thickness or is not one known sheet. `layers` are the
/// board's layers, for the index of each copper sheet.
pub(crate) fn read(
    board: &Properties,
    stack: Option<&str>,
    layers: &CopperLayers,
    notes: &mut Vec<Note>,
) -> Vec<Stratum> {
    let (mut constants, mut tangents) = (0usize, 0usize);
    match sheets(board, stack, layers, &mut constants, &mut tangents) {
        Ok(strata) => {
            if constants > 0 {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!(
                        "{constants} stack layer(s) have a dielectric constant that is not a \
                         number of at least 1; the constant was omitted"
                    ),
                });
            }
            if tangents > 0 {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!(
                        "{tangents} stack layer(s) have a loss tangent that is not a number of \
                         at least 0; the loss tangent was omitted"
                    ),
                });
            }
            strata
        }
        Err(why) => {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!("the material sheets of the layer stack were omitted: {why}"),
            });
            Vec::new()
        }
    }
}

/// [`read`] without its notes: the reason when the sheets cannot be given. `constants` counts
/// the dielectric constants that are not usable, and `tangents` the loss tangents.
fn sheets(
    board: &Properties,
    stack: Option<&str>,
    layers: &CopperLayers,
    constants: &mut usize,
    tangents: &mut usize,
) -> Result<Vec<Stratum>, String> {
    let mut strata: Vec<Stratum> = Vec::new();
    for n in 0..MAX_STACK_LAYERS {
        let key = |part: &str| format!("V9_STACK_LAYER{n}_{part}");
        let Some(name) = board.get(&key("NAME")) else {
            break;
        };
        if stack.is_some_and(|id| left_out(board, n, id)) {
            continue;
        }
        let length = |part: &str| {
            board
                .length_mm(&key(part))
                .map_err(|_| format!("the thickness of {name:?} is not readable"))
        };
        let (copper, dielectric) = (length("COPTHICK")?, length("DIELHEIGHT")?);
        if copper.is_some_and(|t| t < 0.0) || dielectric.is_some_and(|t| t < 0.0) {
            return Err(format!("the thickness of {name:?} is negative"));
        }
        let number = of_stack_record(board, n);
        let is_on = |side: fn(u8) -> Option<Side>| number.and_then(side).is_some();
        let (thickness, layer) = match (copper, dielectric) {
            (None, None) if is_on(overlay_side) || is_on(paste_side) => continue,
            (None, None) => return Err(format!("{name:?} has no thickness")),
            (Some(_), Some(d)) if d > 0.0 => {
                return Err(format!("{name:?} is both copper and dielectric"));
            }
            // A copper layer cannot be passed over like an empty dielectric: the order of the
            // copper would no longer be the board's.
            (Some(t), _) if t <= 0.0 => {
                return Err(format!("the copper of {name:?} is 0 mm thick"))
            }
            (Some(t), _) => {
                let layer = number
                    .and_then(|number| layers.stack_index(number))
                    .filter(|i| strata.iter().all(|s| s.layer != Some(*i)))
                    .ok_or_else(|| format!("{name:?} is not one layer of the board"))?;
                (t, Some(layer))
            }
            (None, Some(d)) if d <= 0.0 => continue,
            (None, Some(d)) => (d, None),
        };
        let text = |part: &str| {
            board
                .get(&key(part))
                .map(str::trim)
                .filter(|v| !v.is_empty())
        };
        let mask = text("DIELTYPE") == Some(SOLDER_MASK) || is_on(solder_mask_side);
        let mut dielectric_constant = None;
        let mut loss_tangent = None;
        let mut dielectric_type = None;
        if layer.is_none() {
            dielectric_type = match text("DIELTYPE") {
                Some(CORE) => Some("core".to_string()),
                Some(PREPREG) => Some("prepreg".to_string()),
                _ => None,
            };
            if let Some(value) = text("DIELLOSSTANGENT") {
                loss_tangent = value
                    .parse::<f64>()
                    .ok()
                    .filter(|df| df.is_finite() && *df >= 0.0);
                *tangents += usize::from(loss_tangent.is_none());
            }
            if let Some(value) = text("DIELCONST") {
                dielectric_constant = value
                    .parse::<f64>()
                    .ok()
                    .filter(|dk| dk.is_finite() && *dk >= 1.0);
                *constants += usize::from(dielectric_constant.is_none());
            }
        }
        strata.push(Stratum {
            kind: match layer {
                Some(_) => StratumKind::Copper,
                None if mask => StratumKind::SolderMask,
                None => StratumKind::Dielectric,
            },
            // Copper without a name is called as in the board's layers: by its number.
            name: number
                .filter(|_| layer.is_some() && name.trim().is_empty())
                .map_or_else(|| name.to_string(), |number| layers.name(number)),
            thickness,
            layer,
            material: text("DIELMATERIAL")
                .filter(|_| layer.is_none())
                .map(str::to_string),
            dielectric_type,
            dielectric_constant,
            loss_tangent,
            finish: None,
            color: None,
            locked: false,
        });
    }
    Ok(strata)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stack of `empty-outline`, one line of keys for each layer.
    const STACK: [&str; 7] = [
        "NAME=Top Paste|LAYERID=16973832",
        "NAME=Top Overlay|LAYERID=16973830",
        "NAME=Top Solder|DIELTYPE=3|DIELCONST=3.500|DIELHEIGHT=0.3937mil|DIELMATERIAL=Solder Resist",
        "NAME=Top Layer|LAYERID=16777217|COPTHICK=1.378mil",
        "NAME=Dielectric 1|DIELTYPE=0|DIELCONST=4.800|DIELHEIGHT=59.4488mil|DIELMATERIAL=FR-4",
        "NAME=Bottom Layer|LAYERID=16842751|COPTHICK=1.378mil",
        "NAME=Bottom Solder|DIELTYPE=3|DIELCONST=3.500|DIELHEIGHT=0.3937mil|DIELMATERIAL=Solder Resist",
    ];

    /// The sheets and notes of [`STACK`] with layer `n` replaced.
    fn with(n: usize, line: &str) -> (Vec<Stratum>, Vec<Note>) {
        let mut text = String::new();
        for (i, own) in STACK.iter().enumerate() {
            let line = if i == n { line } else { *own };
            for field in line.split('|') {
                text.push_str(&format!("|V9_STACK_LAYER{i}_{field}"));
            }
        }
        let mut notes = Vec::new();
        let board = Properties::parse(text.as_bytes());
        // The layers of the board are those of the unchanged stack.
        let own: String = STACK
            .iter()
            .enumerate()
            .flat_map(|(i, own)| own.split('|').map(move |field| (i, field)))
            .map(|(i, field)| format!("|V9_STACK_LAYER{i}_{field}"))
            .collect();
        let layers = CopperLayers::new(&Properties::parse(own.as_bytes()));
        let strata = read(&board, None, &layers, &mut notes);
        (strata, notes)
    }

    #[test]
    fn a_sheet_that_cannot_be_told_leaves_none() {
        assert_eq!(with(0, STACK[0]).0.len(), 5);
        for (n, line, why) in [
            (
                4,
                "NAME=Dielectric 1|DIELTYPE=0",
                "\"Dielectric 1\" has no thickness",
            ),
            (3, "NAME=Top Layer", "\"Top Layer\" has no thickness"),
            (4, "NAME=Dielectric 1|DIELHEIGHT=1.51mm", "is not readable"),
            (4, "NAME=Dielectric 1|DIELHEIGHT=NaNmil", "is not readable"),
            (4, "NAME=Dielectric 1|DIELHEIGHT=-1mil", "is negative"),
            (3, "NAME=Top Layer|COPTHICK=0mil", "is 0 mm thick"),
            (1, "NAME=Top Overlay", "\"Top Overlay\" has no thickness"),
            (
                5,
                "NAME=Bottom Layer|LAYERID=16777217|COPTHICK=1mil",
                "is not one layer",
            ),
            (5, "NAME=Bottom Layer|COPTHICK=1mil", "is not one layer"),
            (
                3,
                "NAME=Top Layer|COPTHICK=1mil|DIELHEIGHT=1mil",
                "both copper and dielectric",
            ),
        ] {
            let (strata, notes) = with(n, line);
            assert!(strata.is_empty(), "{line}");
            assert_eq!(notes.len(), 1, "{line}");
            assert!(
                notes[0].message.contains(why),
                "{line}: {}",
                notes[0].message
            );
        }
    }

    #[test]
    fn a_dielectric_without_height_is_no_sheet() {
        let (strata, notes) = with(4, "NAME=Dielectric 1|DIELHEIGHT=0mil");
        assert_eq!(strata.len(), 4);
        assert!(strata.iter().all(|s| s.kind != StratumKind::Dielectric));
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn an_unusable_constant_is_left_out_with_a_note() {
        for value in ["0", "x", "inf", "-4.8"] {
            let line = format!("NAME=Dielectric 1|DIELHEIGHT=59.4488mil|DIELCONST={value}");
            let (strata, notes) = with(4, &line);
            assert_eq!(strata.len(), 5, "{value}");
            assert_eq!(strata[2].dielectric_constant, None, "{value}");
            assert_eq!(notes.len(), 1, "{value}");
        }
        let (strata, notes) = with(4, "NAME=Dielectric 1|DIELHEIGHT=59.4488mil");
        assert_eq!(strata[2].dielectric_constant, None);
        assert!(notes.is_empty(), "{notes:?}");
    }
}
