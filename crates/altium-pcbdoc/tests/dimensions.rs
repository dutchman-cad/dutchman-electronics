//! Of a dimension only its number is drawn (docs/dimensions.md). Checked here: the number's text,
//! and that nothing in the dimensions stream is lost silently. The records are built here.

use altium_pcbdoc::Altium;
use board_model::{Board, InputFormat, LayerKind, Severity, TextFont};
use std::io::{Cursor, Write};

fn board(name: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    Ok(std::fs::read(path)?)
}

fn dimension_notes(out: &board_model::ReadOutcome) -> Vec<&str> {
    out.notes
        .iter()
        .filter(|n| n.message.contains("imension"))
        .map(|n| n.message.as_str())
        .collect()
}

/// Every one of our test boards has an empty /Dimensions6/Data stream: no note, no geometry.
#[test]
fn empty_dimension_stream_gives_no_note() -> Result<(), Box<dyn std::error::Error>> {
    let out = Altium.read(&board("small-board.PcbDoc")?)?;
    assert!(dimension_notes(&out).is_empty(), "{:?}", out.notes);
    Ok(())
}

/// A record: two bytes that are not read, the length, and the text with its NUL.
fn record(fields: &str) -> Vec<u8> {
    let mut text = fields.as_bytes().to_vec();
    text.push(0);
    let mut out = vec![1, 0];
    out.extend_from_slice(&u32::try_from(text.len()).unwrap_or(0).to_le_bytes());
    out.extend(text);
    out
}

/// A dimension of 1000 mil (25.4 mm), measured toward -X.
fn on(layer: &str, unit: &str) -> Vec<u8> {
    record(&format!(
        "|LAYER={layer}|DIMENSIONKIND=1|USETTFONTS=FALSE|FONT=DEFAULT|TEXT1MIRROR=FALSE\
         |TEXTDIMENSIONUNIT={unit}|TEXTPRECISION=2\
         |REFERENCE0POINTX=2000mil|REFERENCE0POINTY=500mil\
         |REFERENCE1POINTX=1000mil|REFERENCE1POINTY=700mil\
         |ANGLE= 1.80000000000000E+0002|TEXT1X=1200mil|TEXT1Y=800mil\
         |TEXT1ANGLE= 9.00000000000000E+0001|TEXTHEIGHT=60mil|TEXTLINEWIDTH=6mil"
    ))
}

/// `/WideStrings6/Data` with these strings.
fn wide(strings: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, string) in (0u32..).zip(strings) {
        let units: Vec<u8> = (string.encode_utf16().chain([0]))
            .flat_map(u16::to_le_bytes)
            .collect();
        out.extend(index.to_le_bytes());
        out.extend(u32::try_from(units.len()).unwrap_or(0).to_le_bytes());
        out.extend(units);
    }
    out
}

/// Reads our small board with these dimensions and strings, and no texts of its own, and checks
/// the dimension notes and that the copper and the outline are as before.
fn check(
    data: &[u8],
    strings: &[&str],
    mechanical: bool,
    expected: &[&str],
) -> Result<Board, Box<dyn std::error::Error>> {
    let mut file = cfb::CompoundFile::open(Cursor::new(board("small-board.PcbDoc")?))?;
    file.create_stream("/Texts6/Data")?;
    file.create_stream("/WideStrings6/Data")?
        .write_all(&wide(strings))?;
    file.flush()?;
    // Without its texts the board has no designators, so its pads name no part.
    let plain = file.into_inner().into_inner();
    let before = Altium.read(&plain)?;
    let mut file = cfb::CompoundFile::open(Cursor::new(plain))?;
    file.create_stream("/Dimensions6/Data")?.write_all(data)?;
    file.flush()?;
    let bytes = file.into_inner().into_inner();
    let out = if mechanical {
        Altium.read_with_mechanical(&bytes)?
    } else {
        Altium.read(&bytes)?
    };
    assert_eq!(dimension_notes(&out), expected);
    assert!(out
        .notes
        .iter()
        .filter(|n| n.message.contains("imension"))
        .all(|n| n.severity == Severity::Dropped));
    assert_eq!(out.board.copper, before.board.copper);
    assert_eq!(out.board.outline, before.board.outline);
    assert!(out.board.dimensions.is_empty());
    Ok(out.board)
}

/// The note for `count` dimensions of which `drawn` numbers are drawn.
fn said(count: usize, on: &str, drawn: usize) -> String {
    let left = count.saturating_sub(drawn);
    format!(
        "{count} dimension(s){on}: their lines, arrows, and link to the measured points are \
         omitted; {drawn} number(s) are drawn as plain text and {left} are omitted"
    )
}

#[test]
fn numbers_are_drawn_where_the_record_puts_them() -> Result<(), Box<dyn std::error::Error>> {
    let data = [
        on("MECHANICAL1", "Millimeters"),
        on("MECHANICAL1", "Centimeters"),
    ]
    .concat();
    let strings = ["25.40", "2.54 (cm)"];
    let out = check(&data, &strings, true, &[&said(2, " on MECHANICAL1", 2)])?;
    assert_eq!(out.texts.len(), 2);
    for (text, content) in out.texts.iter().zip(strings) {
        assert_eq!(text.content, content);
        assert!((text.at.x - 30.48).abs() < 0.001 && (text.at.y - 20.32).abs() < 0.001);
        assert!((text.height - 1.524).abs() < 0.001);
        assert!((text.rotation_deg - 90.0).abs() < 1e-9);
        assert!(!text.mirrored);
        assert!(matches!(
            text.font,
            TextFont::Stroke { width, .. } if (width - 0.1524).abs() < 0.001
        ));
        assert_eq!(
            out.layers.get(text.layer).map(|l| l.kind),
            Some(LayerKind::Other)
        );
    }
    // A plain read draws no mechanical layer, so no number either.
    let plain = check(&data, &strings, false, &[&said(2, " on MECHANICAL1", 0)])?;
    assert!(plain.texts.is_empty());
    Ok(())
}

/// A string that does not hold the measured length, and a number of strings that is not the
/// number of dimensions: nothing is guessed.
#[test]
fn a_number_that_does_not_fit_its_record_is_not_drawn() -> Result<(), Box<dyn std::error::Error>> {
    let data = on("MECHANICAL1", "Millimeters");
    for strings in [&["125.40"][..], &["25.41"], &["25.40", "25.40"], &[]] {
        let out = check(&data, strings, true, &[&said(1, " on MECHANICAL1", 0)])?;
        assert!(out.texts.is_empty());
    }
    Ok(())
}

#[test]
fn layer_names_are_listed_once_and_cut_short() -> Result<(), Box<dyn std::error::Error>> {
    let data: Vec<u8> = (1..=9)
        .chain([1])
        .flat_map(|n| on(&format!("L{n}"), "Millimeters"))
        .collect();
    check(
        &data,
        &[],
        true,
        &[&said(
            10,
            " on L1, L2, L3, L4, L5, L6, L7, L8, and other layers",
            0,
        )],
    )?;
    check(
        &on("\u{1b}[2J", "Millimeters"),
        &[],
        true,
        &[&said(1, "", 0)],
    )?;
    Ok(())
}

/// A length that runs past the stream, a header cut short, and bytes that are not a dimension
/// end the count with a note, after the records before them.
#[test]
fn damaged_records_end_with_a_note() -> Result<(), Box<dyn std::error::Error>> {
    let good = on("MECHANICAL1", "Millimeters");
    let damaged = format!(
        "/Dimensions6/Data is damaged or cut short at byte {}; the dimensions from there on are \
         omitted",
        good.len()
    );
    for tail in [&[1, 0, 0xff, 0xff, 0xff, 0xff][..], &[1, 0, 5], &[0; 37]] {
        let data = [good.as_slice(), tail].concat();
        check(
            &data,
            &[],
            true,
            &[&damaged, &said(1, " on MECHANICAL1", 0)],
        )?;
    }
    Ok(())
}
