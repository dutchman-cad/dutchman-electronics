//! What we look for in each input format. docs/board-data.md has the same table for people.

use board_model::Board;

/// Do we look for connectors, test points, buttons, jumpers, sockets, and plugs in this format?
/// Its reader has to give each pad's part, number, net, and place.
pub(crate) fn looks_beyond_leds(format: &str) -> bool {
    matches!(
        format,
        "kicad_pcb"
            | "eagle_brd"
            | "altium_pcbdoc"
            | "ipc2581"
            | "odbpp"
            | "gencad"
            | "librepcb"
            | "fritzing"
            | "tscircuit_circuit_json"
    )
}

/// Do we look for switches in this format? In a Circuit JSON file, only for the parts that it
/// calls a switch itself (`ftype` `simple_switch`).
pub(super) fn finds_switches(format: &str) -> bool {
    is_first(format) || format == "tscircuit_circuit_json"
}

/// Do we look for heat sink surfaces in this format? That also takes pours with their nets: a
/// GenCAD file has no pours, and a Fritzing sketch does not say which net a copper fill is on.
pub(crate) fn finds_surfaces(format: &str) -> bool {
    looks_beyond_leds(format) && !matches!(format, "gencad" | "fritzing")
}

/// The formats that had these lists before the others. We keep their files byte for byte: an
/// empty list of connectors is written, and pads are taken as they are.
pub(super) fn is_first(format: &str) -> bool {
    matches!(format, "kicad_pcb" | "eagle_brd")
}

/// Does the file never hold the copper of its pours?
pub(super) fn never_saves_fills(format: &str) -> bool {
    format == "librepcb"
}

/// Whether the file states the board's thickness, for formats whose readers put the answer into
/// the board. (KiCad and Eagle boards give it in their circuit facts.)
pub(super) fn states_thickness(format: &str, board: &Board) -> bool {
    match format {
        // The thickness is a sum. The reader gives the sheets only when it knows all of them.
        "altium_pcbdoc" => !board.strata.is_empty(),
        _ => board.thickness.is_some() && !board.thickness_assumed,
    }
}
