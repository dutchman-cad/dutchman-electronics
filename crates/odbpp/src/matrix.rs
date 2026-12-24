//! `matrix/matrix`: `STEP { ... }` and `LAYER { ... }` blocks of `KEY=VALUE` lines
//! (docs/odbpp/format-notes.md).
use super::*;
use std::collections::BTreeMap;

/// The most steps, layers and keys per block we read.
const MAX_STEPS: usize = 256;
const MAX_LAYERS: usize = 4096;
const MAX_KEYS_PER_BLOCK: usize = 64;

/// One step of the job (a board or a panel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixStep {
    /// `COL`: the step's column, from 1.
    pub column: u32,
    pub name: String,
}

/// One layer row of the matrix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixLayer {
    /// `ROW`, from 1; layers are kept in this order.
    pub row: u32,
    /// `CONTEXT`: `BOARD` or `MISC`.
    pub context: String,
    /// `TYPE`: `SIGNAL`, `SOLDER_MASK`, `DRILL` and the like, as written.
    pub kind: String,
    pub name: String,
    /// `POLARITY`: `POSITIVE` in all our exports.
    pub polarity: String,
    /// `DIELECTRIC_TYPE`, on dielectric layers.
    pub dielectric_type: Option<String>,
    /// `START_NAME` and `END_NAME`, on drill layers: the copper layers it spans.
    pub span: Option<(String, String)>,
}

/// The step and layer matrix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matrix {
    pub steps: Vec<MatrixStep>,
    /// In row order.
    pub layers: Vec<MatrixLayer>,
    /// Keys inside blocks that we do not use.
    pub unknown_keys: usize,
    /// Blocks that are neither `STEP` nor `LAYER`.
    pub unknown_blocks: usize,
}

type Block = BTreeMap<String, String>;

fn required<'a>(b: &'a Block, kind: &str, key: &str) -> Result<&'a str, ReadError> {
    b.get(key)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| bad(format!("matrix: a {kind} has no {key}")))
}

fn positive(b: &Block, kind: &str, key: &str) -> Result<u32, ReadError> {
    required(b, kind, key)?
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| {
            bad(format!(
                "matrix: {key} of a {kind} is not a positive number"
            ))
        })
}

pub(super) fn parse(bytes: &[u8]) -> Result<Matrix, ReadError> {
    let all = lines(bytes, MAX_MATRIX_BYTES, "matrix/matrix")?;
    let mut matrix = Matrix {
        steps: Vec::new(),
        layers: Vec::new(),
        unknown_keys: 0,
        unknown_blocks: 0,
    };
    let mut open: Option<(String, Block)> = None;
    for line in &all {
        match open.take() {
            None => {
                let kind = line
                    .strip_suffix('{')
                    .map(str::trim)
                    .filter(|k| !k.is_empty() && !k.contains('='))
                    .ok_or_else(|| bad("matrix: expected a block like `LAYER {`"))?;
                open = Some((kind.to_string(), Block::new()));
            }
            Some((kind, block)) if line == "}" => finish(&mut matrix, &kind, &block)?,
            Some((kind, mut block)) => {
                let (k, v) = key_value(line)
                    .ok_or_else(|| bad(format!("matrix: a line in a {kind} is not KEY=VALUE")))?;
                if block.len() >= MAX_KEYS_PER_BLOCK {
                    return Err(bad(format!("matrix: a {kind} has too many keys")));
                }
                if block.insert(k.to_string(), v.to_string()).is_some() {
                    return Err(bad(format!("matrix: a {kind} gives {k} twice")));
                }
                open = Some((kind, block));
            }
        }
    }
    if open.is_some() {
        return Err(bad("matrix: a block is not closed"));
    }
    if matrix.steps.is_empty() {
        return Err(bad("matrix: the job lists no step"));
    }
    matrix.layers.sort_by_key(|l| l.row);
    let mut rows = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut folders = BTreeSet::new();
    for l in &matrix.layers {
        if !rows.insert(l.row) {
            return Err(bad(format!("matrix: row {} is used twice", l.row)));
        }
        if !names.insert(l.name.as_str()) {
            return Err(bad(format!("matrix: layer {} is listed twice", l.name)));
        }
        // Two layers in one folder would read its files again for each of them.
        if folder_name(&l.name).is_some_and(|folder| !folders.insert(folder)) {
            return Err(bad(format!(
                "matrix: layer {} has the folder of another layer",
                l.name
            )));
        }
    }
    Ok(matrix)
}

fn finish(matrix: &mut Matrix, kind: &str, b: &Block) -> Result<(), ReadError> {
    let used: &[&str] = match kind {
        "STEP" => &["COL", "NAME"],
        "LAYER" => &[
            "ROW",
            "CONTEXT",
            "TYPE",
            "NAME",
            "POLARITY",
            "OLD_NAME",
            "COLOR",
            "DIELECTRIC_TYPE",
            "START_NAME",
            "END_NAME",
        ],
        _ => {
            matrix.unknown_blocks = matrix.unknown_blocks.saturating_add(1);
            return Ok(());
        }
    };
    matrix.unknown_keys = matrix
        .unknown_keys
        .saturating_add(b.keys().filter(|k| !used.contains(&k.as_str())).count());
    if kind == "STEP" {
        if matrix.steps.len() >= MAX_STEPS {
            return Err(bad("matrix: too many steps"));
        }
        matrix.steps.push(MatrixStep {
            column: positive(b, kind, "COL")?,
            name: required(b, kind, "NAME")?.to_string(),
        });
        return Ok(());
    }
    if matrix.layers.len() >= MAX_LAYERS {
        return Err(bad("matrix: too many layers"));
    }
    let optional = |k: &str| b.get(k).filter(|v| !v.is_empty()).cloned();
    matrix.layers.push(MatrixLayer {
        row: positive(b, kind, "ROW")?,
        context: required(b, kind, "CONTEXT")?.to_string(),
        kind: required(b, kind, "TYPE")?.to_string(),
        name: required(b, kind, "NAME")?.to_string(),
        polarity: required(b, kind, "POLARITY")?.to_string(),
        dielectric_type: optional("DIELECTRIC_TYPE"),
        span: optional("START_NAME").zip(optional("END_NAME")),
    });
    Ok(())
}
