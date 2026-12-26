# altium-pcbdoc

Reads Altium `.PcbDoc` boards into the neutral board model in `board-model`.
A `.PcbDoc` is an OLE / Compound File Binary container; the board's data lives in streams such
as `Board6/Data` and `Tracks6/Data`. We wrote the reader from our own test boards, as
CONTRIBUTING.md and LEGAL.md require.

## Depends on

- `board-model` (path).
- `cfb`, which opens the container.
- `miniz_oxide`, which unpacks the zlib-compressed 3D models stored in the board, within a size cap.

## Public entry points

Read `src/lib.rs`:

- `Altium`, which implements `board_model::InputFormat` (`detect`, `read`, `read_mapped`,
  `layers`, `model_checksum`).
- `list_streams` and `StreamInfo`, which list the streams of a container.
- `model_checksum`, Altium's checksum of a model file.
- The `project` module for `.PrjPcb` project files (project parameters and the boards a project
  links) and the `privacy` and `special_strings` modules.

Anything in the file that the reader does not retain is reported as a `Note`.

We compare layer names in text properties without regard to ASCII case or spaces
through one [shared function](src/layer_name.rs). For example, `TOPOVERLAY`,
`Top Overlay`, and `topoverlay` have the same comparison key. Component records
on Top or Bottom Overlay take that side for placement. Unknown component sides
and plane names keep their spelling in a note. Layer bytes still decide where
drawings and text belong: a component on Top Overlay can have its designator on
a mechanical layer, which a plain read reports as omitted. A read that keeps
mechanical drawings retains that text on its mechanical layer. We preserve
display names and explicit layer mappings as written.

## What is supported

See [Altium support](../../docs/support/altium.md).

## Tests

`tests/*.rs` hold one file per feature area (copper, vias, planes, texts, models, variants,
robustness, and so on). The boards they read are in `tests/boards`: `.PcbDoc` files we made, one
feature each, with the LICENSE for the font used by the text boards. `tests/hostile` holds
malformed inputs the reader must refuse without panicking, and `tests/gerber` holds Altium's own
Gerber exports used to cross-check geometry (see its `README.txt`).
