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
   `*.3dshapes` folders directly in the project root. Inside a library folder
   we drop the link's variable, absolute-path or drive prefix and keep its
   remaining path parts. We try the longest trailing path first, then shorter
   suffixes down to the bare file name at the root. Finally we look for that
   name at any depth below the root, up to eight folders deep. The walk shares
   a limit of 100000 entries across the project search folders and never follows
   symlinked directories. Names and extensions match without case sensitivity,
   including `3DModels`, `*.3dshapes` names and `.STEP`.
   If several files have the same name, we prefer the one whose parent folders
   match the most trailing folders in the link, then the shortest relative path
   (fewest folders, then fewest characters), then sorted path order. A note says
   it was chosen among N files. At each suffix, mesh links try `.step` before
   `.stp`; recursive matches prefer `.step` when trailing-folder scores tie.
3. Installed KiCad libraries, including paths from `kicad_common.json`.
   We prefer the version that saved the board, then newer versions before
   older ones. Discovery covers native Windows, macOS and Linux layouts and
   system and per-user Flatpak layouts.
4. Folders passed with `--models`, in their given order, trying the link's
   subfolders and then the bare file name.

Put project models in `3dmodels`, with `*.3dshapes` folders inside, just like
KiCad's model library. For example, a board in `boards/controller.kicad_pcb`
can share `3dmodels/Connector.3dshapes/socket.step` beside
`controller.kicad_pro` in the parent folder.

A `.wrl` or `.wrz` link uses a same-name `.step` or `.stp` file; meshes are not
imported. File-size limits still apply. Only a bare-name match without folder
agreement gets the 10-times pad-size check. Exact paths, KiCad's installed
libraries, and trailing matches of at least two path parts (folder and filename)
are trusted. We measure vertices, circles used by edges (in their planes), and
B-spline control hulls; unrelated placement origins and directions do not enlarge
the bounds. Unresolved links are reported. Where applicable, we use a standard body
with `--bodies standard`, then the board's own body, otherwise omit the component.
Altium links still require their saved checksum.

Set `DUTCHMAN_ELECTRONICS_KICAD=none` to disable installed library discovery for
testing or reproducible runs. Project and explicitly supplied folders still work.

## Manifest fields

The package keeps the `dutchman.parts/1` schema and adds these fields:

| Field | Meaning |
|---|---|
| `parts[].model_source` | Source of a component body: `embedded` (held in the board), `file` (saved link resolved directly), `project` (project folder), `kicad` (installed library), `user` (`--models` folder), `standard` (generated standard body), or `board` (board-defined body). |
| `model_sources` | Counts once per component, with all seven source keys above plus `missing`, including zeros. For a component with multiple bodies, the first successfully placed body determines its count. |
| `missing_models` | Unresolved links, with `designator`, `footprint`, `link`, and `fallback` (`standard`, `board`, or null). At most 1000 entries; a note counts additional entries. |
| `kicad_install_found` | Present for KiCad boards: whether installed library discovery found an installation or library. |
| `kicad_version_used` | Present when an installed library supplies a model; identifies the first library version used. |

A library version of `unknown` means we found a stock library folder but no
versioned configuration or installation path that identifies its version. The
model can still be used; we do not guess the library version from the board's
saved version or the model file's contents.

## Later: a KiCad plugin

If we build a KiCad plugin later, it will follow KiCad's official conventions:
KiCad's IPC API, its Plugin and Content Manager packaging,
`${KIPRJMOD}`-relative model paths, and KiCad's own folder names such as
`3dmodels`. No plugin is built now.
