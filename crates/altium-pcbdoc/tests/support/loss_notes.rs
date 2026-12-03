// The package identity test freezes these accounting notes for every CC0 fixture.
// Geometry tests continue to reject every other diagnostic.
pub fn accounting_note(note: &board_model::Note) -> bool {
    note.message.contains("partially represented record(s)")
        || note.message.contains("partially represented stream")
        || note.message.starts_with("1 source stream ")
}
