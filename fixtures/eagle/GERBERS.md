# Eagle CAM reference inventory

We record one row per reference file, repeating the board name for a set.
Repository and commit must match `boards.tsv`. Files are supplied locally as
`$DUTCHMAN_EAGLE_GERBERS/<name>/<path>`. Tests fetch nothing. SHA-256 hashes
cover each file's exact bytes. ZIP references still need archive support;
we do not label them usable by extracting and silently changing their hash.

`usable` requires a verified publication, license, matching CAM revision and
successful read without unknown-command notes. Other statuses explain exclusions.
`unverified` with an empty path means we could not inspect the repository;
it does **not** mean no Gerbers were published. Current license entries name
the board's license only; CAM licensing remains unverified until inspection.

## Edge: explicit comparison roles

Edge is the only candidate matching the pinned panel board. The other nine
boards' exclusions are recorded in `gerbers.tsv`. Edge remains `pending`
until a complete read has been checked for unknown-command notes.

We stage byte-identical, hash-checked reference files and generate our own job:

```sh
python3 tools/layer-compare/eagle_crosscheck.py --stage-edge "$DUTCHMAN_EAGLE_GERBERS" --output .lane/edge-reference
```

The generated `edge-roles.gbrjob` is comparison metadata we wrote, not a
published reference. It assigns GTL/GL2/GL3/GBL to copper positions 1–4
(Eagle layers 1/2/15/16), GTS/GBS to negative top/bottom solder mask,
GTO/GBO to legend, GTP/GBP to paste, and GKO to profile. TXT.0102,
TXT.0115 and TXT.0116 are plated spans 1–2, 1–3 and 1–4 respectively.
All fourteen hashes must agree before staging writes any reference bytes.
The stage directory must be separate from the supplied reference directory.

The initial empty layer listing was caused by file detection: these layer
files start with `G75*`, while detection accepted only `%` or `G04` at the
start. The layer parser already supports G75, zero OF, inch units and IPPOS.
The detection regression uses original hand-written CC0 text, not CAM bytes.
