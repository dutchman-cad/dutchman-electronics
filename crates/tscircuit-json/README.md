# tscircuit-json

Reads tscircuit Circuit JSON (a board's compiled output, one JSON array of typed elements) into
the neutral board model in `board-model`. We wrote it from the public description of the
`circuit-json` package and from boards we generated ourselves; the versions tested against are
named in `src/lib.rs`.

## Depends on

- `board-model` (path).
- `serde_json`, which parses the Circuit JSON text.

## Public entry points

Read `src/lib.rs`:

- `CircuitJson`, which implements `board_model::InputFormat` (extensions `circuit.json` and
  `tsx`; the command compiles a `.tsx` source to Circuit JSON first).
- `CircuitJson::read_board` and `read_board_mapped`: read one board, chosen by its one-based
  index in file order.
- `CircuitJson::layers_of_board`: list a board's layers.

Elements the reader does not retain are counted in a `Note`; nothing is dropped silently.

## What is supported

See [tscircuit support](../../docs/support/tscircuit.md) and the
[feature gaps](../../docs/tscircuit-feature-gaps.md).

## Tests

Unit tests are in `src/tests.rs`; `tests/layer_mapping.rs` and `tests/mutations.rs` cover layer
roles and malformed input. The boards are in `tests/boards`, each as a `.tsx` source and its
`.circuit.json`, described in `tests/boards/README.txt`.
