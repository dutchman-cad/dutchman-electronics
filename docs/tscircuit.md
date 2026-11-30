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
