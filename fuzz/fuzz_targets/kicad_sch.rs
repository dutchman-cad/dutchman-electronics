//! The text of a KiCad `.kicad_sch` as the first file of a schematic. Every sheet it names gets
//! the same text without its own sheets, so that sheet pins and names over sheets are tried too.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let project = kicad_sch::Project::parse("p", data);
    // A changed word: the parser counts it as an unknown item.
    let mut below = data.to_vec();
    let word = b"(sheet";
    let mut at = 0;
    while let Some(found) = below
        .get(at..)
        .and_then(|rest| rest.windows(word.len()).position(|w| w == word))
    {
        let last = at + found + word.len() - 1;
        if let Some(byte) = below.get_mut(last) {
            *byte = b'x';
        }
        at = last;
    }
    let _ = kicad_sch::read_schematic("first.kicad_sch", data, project.as_ref(), &mut |_| {
        Ok(below.clone())
    });
});
