# KiCad component models

## Where we look

The project root is the folder holding a `.kicad_pro` with the same stem as the
board: for `controller.kicad_pcb`, we look for `controller.kicad_pro`. We check
the board's folder first, then its parent, then its grandparent. The nearest
match wins. If none exists, we use the board's folder. `${KIPRJMOD}` always
expands to this root, even if the environment defines a different value.

We stop at the first usable file in this order:

1. The link as saved in the board, absolute or relative to the board's folder.
   We expand `${VAR}` and `$(VAR)` from the process environment, then the
   selected KiCad version's user variables, then its stock library meanings.
   `KIPRJMOD` has the special meaning above.
2. Project model folders, in order: `3dmodels` in the project root,
   `packages3d` in the project root, `Models` in the board's folder, then
   `*.3dshapes` folders directly in the project root, then the board folder itself (non-recursive). Inside a library folder
   we drop the link's variable, absolute-path, or drive prefix and keep its
   remaining path parts. We try the longest trailing path first, then shorter
   suffixes down to the bare file name at the root. Finally we look for that
   name at any depth below the root, up to eight folders deep. Each root is walked once per read and cached, with a limit of 100000 entries per root
   and 800000 entries overall. A note reports entry/depth limits and skipped
   symlinked folders. Names and extensions match without case sensitivity,
   including `3DModels`, `*.3dshapes` names and `.STEP`.
   If several files have the same name, we prefer the one whose parent folders
   match the most trailing folders in the link, then the shortest relative path
   (fewest folders, then fewest characters), then sorted path order. A note says
   it was chosen among N files. At each suffix, mesh links try `.step` before
   `.stp`; recursive matches prefer `.step` when trailing-folder scores tie.
3. Installed KiCad stock libraries, using the same trailing-path suffix and
   bounded recursive name matching as step 2. Direct hits through variables
   from `kicad_common.json` remain `file` sources.
   We prefer the version that saved the board, then newer versions before
   older ones. Discovery covers native Windows, macOS, and Linux layouts and
   system and per-user Flatpak layouts.
4. Folders passed with `--models`, in their given order, using the same suffix and bounded name matching.

Put project models in `3dmodels`, with `*.3dshapes` folders inside, just like
KiCad's model library. For example, a board in `boards/controller.kicad_pcb`
can share `3dmodels/Connector.3dshapes/socket.step` beside
`controller.kicad_pro` in the parent folder.

A link that starts with `kicad-embed://` names a model the board holds. We look in
the board's `embedded_files` list first, then the footprint's own, and use the
unpacked file as the body (`model_source` `embedded`) with no search. When both lists hold
different files under the name, the board's is used and a note says that the footprint's is
omitted. A name that is in neither list stays an unresolved link with a warning; data that
cannot be unpacked gets a warning and the link is searched like any other. All embedded files
share a 256 MiB unpacking limit.

We do not check a model's checksum, because we have not worked out how it is made, and a note
says so. A file with no checksum is read with a warning. So we can read a model that KiCad
refuses. What KiCad 10.0.9 does with a wrong or a missing checksum, and how it saves a model
that a footprint holds, is in the
[test board's notes](../crates/kicad-pcb/tests/boards/k10-embedded-models.README.txt).

A model's `opacity` is read as KiCad saves it: none when the file states none, and 0 for a body
that KiCad does not draw
([test board](../crates/kicad-pcb/tests/boards/k10-model-opacity.README.txt)).

A `.wrl`, `.wrz` or `.stl` link uses a same-name `.step` or `.stp` file; meshes are not
imported. Each candidate must start with `ISO-10303-21` after an optional UTF-8
BOM and whitespace; rejected files get an Info note and lookup continues.
File-size limits still apply. Only a bare-name match without folder
agreement gets the 10-times pad-size check. Exact paths, KiCad's installed
libraries, and trailing matches of at least two path parts (folder and filename)
are trusted. We measure vertices, circles used by edges (in their planes), and
B-spline control hulls; unrelated placement origins and directions do not enlarge
the bounds. Unresolved links are reported. Where applicable, we use a standard body
with `--bodies standard`, then the board's own body, otherwise omit the component.
Altium links still require their saved checksum.

Set `DUTCHMAN_ELECTRONICS_KICAD=none` to disable installed library discovery for
testing or reproducible runs. It also disables `kicad_common.json` discovery.
Process environment expansion, project, and explicitly supplied folders still work.

## Converting to KiCad

The list above is for packages. `convert --to kicad` of a KiCad board keeps the board's links
instead, and reads only a file that stands where a link of the board's own leads; see
[links of a KiCad board](neutral-format/adapters.md#links-of-a-kicad-board).

## Manifest fields

The package keeps the `dutchman.parts/1` schema and adds these fields:

| Field | Meaning |
|---|---|
| `parts[].model_source` | Source of a component body: `embedded` (held in the board), `file` (saved link resolved directly), `project` (project folder), `kicad` (installed library), `user` (`--models` folder), `standard` (generated standard body), or `board` (board-defined body). |
| `model_sources` | Counts once per component, with all seven source keys above plus `missing`, including zeros. For a component with multiple bodies, the first successfully placed body determines its count. |
| `missing_models` | Components with unresolved or unreadable bodies, with `designator`, `footprint`, `link`, and `fallback` (`standard`, `board`, or null). `partial: true` means some bodies were placed and others were missing. At most 1000 entries; a note counts additional entries. |
| `kicad_install_found` | Present for KiCad boards: whether installed library discovery found an installation or library. |
| `kicad_version_used` | Present when an installed library supplies a model; identifies the first library version used. |

A library version of `unknown` means we found a stock library folder but no
installation path that identifies its version. Configuration versions alone
do not identify a stock library; a shared Linux/Flatpak folder is never assigned
to every configuration version. The
model can still be used; we do not guess the library version from the board's
saved version or the model file's contents.

Free bodies have no `model_source` and are excluded from component counts and
`missing_models`. Only step-3 stock-library hits use `kicad` and
`kicad_version_used`; step-1 hits always use `file`.

## Later: a KiCad plugin

If we build a KiCad plugin later, it will follow KiCad's official conventions:
KiCad's IPC API, its Plugin and Content Manager packaging,
`${KIPRJMOD}`-relative model paths, and KiCad's own folder names such as
`3dmodels`. No plugin is built now.

## Model scale

We rewrite supported STEP geometry in the model frame before applying the model
rotation, offset, and footprint placement. Uniform scale uses length rewriting.
Non-uniform positive scale transforms points, directions, and vector magnitudes;
tilted planes get a recomputed normal, aligned circles become ellipses and cylinders become linear extrusions. Spline
control points change while weights remain unchanged. Unsupported geometry keeps
the original body and receives a Degraded note. We conservatively refuse cones,
spheres, tori, tilted circles/cylinders, offsets, parameter-space curves, and assembly
transforms. We compared the result with KiCad's own export; see the support notes for KiCad.
