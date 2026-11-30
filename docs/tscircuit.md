# Linking a tscircuit board

A linked board uses one mode. Choose it when linking the `.tsx` entry:

```sh
dutchman-electronics read src/power.board.tsx --out parts --json --tscircuit-mode follow-build
```

With `package.json` in the project root, this reads
`dist/src/power/circuit.json`. The final extension and a trailing `.board` or
`.circuit` are removed from the entry path. Follow-build never runs tsci and
never scans source imports. Run `tsci build` yourself to create or update the
file. A missing file gives an error naming the expected path.

Choose `--tscircuit-mode build` to run `tsci export -f circuit-json` into a
temporary file instead. Dutchman writes nothing to dist. A saved dist file is
ignored in this mode. Without an option, an existing dist file selects
follow-build; otherwise build is selected. The saved output's age is irrelevant.

The manifest records `circuit_json_source` as an object with `mode` and, for
follow-build, the project-relative `path` to Circuit JSON. Build mode omits
`path`. Follow-build tracks only the saved file in `source_inputs`, with role
`circuit-json`. Build tracks the entry, imports, package manifests, configuration
and lockfiles, with fingerprints and flags for imports outside the project.
Linking a `.circuit.json` directly records mode `circuit-json` with its relative
path, and tracks only itself. All manifest paths use `/`.

Rust callers can use one selection for reading and packaging:

```rust,ignore
let selection = package::Selection {
    tscircuit_mode: Some(package::TscircuitMode::FollowBuild),
    ..Default::default()
};
let bytes = package::read_input_selected(&entry, &selection)?;
let parts = package::build_selected(&entry, &bytes, &[], &[], &selection)?;
```

Callers using `package::open` set the same mode in `package::Open` and in the
packaging selection. Source opening performs the read or export once;
packaging uses those bytes. The CLI does this automatically.

## Models linked by URL

A part can link a STEP model by URL (`model_step_url`). We download it once, over `https` only, into the Dutchman
cache folder, and read it from there afterward:

```sh
dutchman-electronics read board.circuit.json --out parts --json --no-downloads
```

`--no-downloads` (or `DUTCHMAN_NO_DOWNLOADS=1`) turns the download off; a model already in the cache is still used.
The limits are 3 redirects, 50 MB and 30 seconds for one model, with no cookies or credentials. A model that cannot
be had, and a part that links only a mesh (OBJ, GLB, WRL), gets the generic body of its footprint string and a note.
The rules are on one page in [privacy](privacy.md).

Rust callers pass a `download::Downloader` in `Selection::downloads`; without one nothing is downloaded and no cache
is read.

## Generic bodies

A part with no model of its own, or whose model could not be had, gets the body tscircuit itself draws for its
footprint string (chips 01005 to 2512, SOIC, TSSOP, MSOP, SOT-23, SOT-23-5, SOT-223, SOD-123 and its flat variants, DIP,
QFN, QFP, TQFP, LQFP, pin headers, female headers, SMD LEDs), as exact STEP solids with tscircuit's colors. The string's
options set the size (`soic8_w7.5mm`, `pinrow6_p2.54`, `pinrow4_rows2`, `pinrow2_female`) and the color
(`led0603_color(red)`). A part tscircuit draws no body for falls back to a standard body recognized from its pads.
The package says which: `model_sources.standard` counts them, and each part has a note naming the body. The source of
the bodies is credited in [THIRD-PARTY-tscircuit.md](../THIRD-PARTY-tscircuit.md).

## Look

A tscircuit board takes the look of tscircuit's own 3D view unless the board names a color: solder mask `#0f4f30`
(opaque), pads and plating `#ffe066`, silkscreen `#ffffff`, board edge `#386f50`.
