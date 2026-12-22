# board-model

The neutral circuit-board model that every reader fills and every writer consumes: outline,
layers, copper, text, silkscreen, components, appearance, and the notes a reader leaves about
what it could not keep. All lengths are millimeters, all angles degrees counter-clockwise, Y up.
No Dutchman dependencies, and no dependencies at all in `Cargo.toml`; it knows nothing about any
one file format.

```text
board file --InputFormat::read--> Board (this crate) --Dutchman's writer--> .sc
```

## Public entry points

Read `src/lib.rs`:

- `Board`, with `Outline`, `Contour`, `Segment`, `Layer`, `CopperItem`, `Graphic`, `Text`,
  `Placement`, `Variant`, `Appearance`, and `Stack` for its parts.
- `Keepout`: an area with its layers and whether it keeps out tracks, vias, pads, poured copper,
  and parts, each yes, no, or not stated. Only a read that keeps a design gives keepouts.
- `InputFormat`, the trait every reader implements: `id`, `name`, `extensions`, `detect`, `read`,
  and the optional `read_mapped`, `layers`, `lists_layers`, and `model_checksum`.
- `ReadOutcome`, `ReadError`, `Note`, and `Severity`: what a read returns, and how a reader
  records each loss instead of dropping it silently.
- `LayerMap` (`layer_mapping.rs`), `LayerListing` and `copper_stack` (`layer_list.rs`),
  `map_pad_roles` and `map_pad_roles_with_unplaced` (`pad_mapping.rs`), and the `input_limits` module (`MAX_INPUT_BYTES` and the
  other limits readers share).

## Tests

Unit tests sit in `#[cfg(test)]` modules beside the code in `src/`. There are no test boards
here; each reader crate tests its own format against the model.

The formats that fill this model are described in [what we read](../../docs/support/README.md).
