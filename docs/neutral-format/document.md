# Document, fidelity, and validation

## Envelope and schema

We propose `format: "name.pcb"`, `format_version: "1.0"`, and separate
`report_version: "1"`. These identify our document and report, not a source
application release. The envelope contains `units` (millimeter, degree),
`tolerances`, `project`, ID-keyed `boards`, `resources`, `source_fidelity`,
`extensions`, and `notes`. Empty collections remain present; optional scalar
values are absent when unknown. Schema descriptions must state every field's
units, frame, default/inheritance behavior, reference target, and ordering.

The first implementation must publish a JSON Schema Draft 2020-12 for each
supported version, generated from the same public types used by the library,
with a stable schema identifier and checked-in artifact. This review defines
the schema contract; it does not add a working schema or serializer. Examples,
positive fixtures, and negative fixtures must validate before we freeze 1.0.
A schema validates shape; semantic validation also checks references and geometry.

Core fields are closed: unknown core fields are errors. Extensions live under
namespaced keys and declare their version and whether they are required to interpret
the document; they carry typed JSON values or named resource references. An unknown
required extension refuses semantic conversion. An optional one survives neutral
round trips; a writer that cannot transfer it reports the omission. Extensions must
not override core semantics.

IDs are unique within the document, opaque UTF-8 strings, scoped by their entity
collection in references. We preserve persistent source IDs through a namespace;
otherwise assign deterministic source-location IDs. Generated IDs are deterministic
for identical input and options. Names do not become IDs. Semantic equality can
establish an ID bijection across formats; ambiguity is a failure, not a position fit.

## Canonical JSON and compact representation

Canonical JSON uses RFC 8785 serialization, UTF-8, no BOM, no duplicate keys,
finite binary64 numbers, normalized positive zero, and no insignificant whitespace.
Object keys follow RFC 8785 order. ID maps are maps, not unordered entity arrays.
Sets serialize as sorted unique ID arrays; paths, stack order, table rows, rule
precedence, and route sequences retain their meaningful order. Strings retain
code points without Unicode normalization. Source strings invalid in UTF-8 need
an explicit source-byte carrier and a decoding note. No timestamps, absolute
machine paths, random IDs, or environment-derived fonts enter generated output.

Embedded bytes use RFC 4648 base64 with padding and no line breaks. Resource digest
is over raw bytes, not base64. Neutral JSON is self-contained when resources are
embedded; linked resources may remain links, explicitly unresolved. A document's
SHA-256 is over canonical bytes; it is not stored in a self-referential field.

We propose optional deterministic CBOR (RFC 8949) after JSON stabilizes, using the
same logical fields and native byte strings for resources. Use preferred numeric
encodings, deterministic map order, no indefinite lengths, and no application tags
unless versioned. CBOR-to-JSON-to-CBOR must preserve all typed values. Binary output
is an encoding choice, not a second model; it must not add hidden semantics.
Compression is deferred until deterministic framing and expansion limits are proven.

## Versioning and migrations

A released major version fixes field meanings, units, frames, identity, and geometry
invariants. Removing or renaming fields, changing what a field means or how its
numbers are represented, or adding required fields needs a new major version. A
minor version may add optional fields with defined absent semantics. Readers accept
only versions they explicitly support; they do not silently ignore newer core
fields. Early drafts are not a promise of compatibility before the 1.0 freeze.

We publish supported source/target version pairs and explicit migration functions.
A migration validates its input, writes a new document, records old/new versions,
and produces decode/encode-style notes. It never overwrites the original.
Down-migration refuses unrepresentable content unless the caller allows the named
losses. There is no automatic migration based on a file extension. Historical
schemas and golden documents stay available. Source application versions remain
metadata and capability selectors inside their owning adapters.

## Notes and transfer accounting

Every operation returns a report alongside its result. A note has stable `code`,
`severity`, `stage` (`decode`, `migrate`, `check`, `encode`, `resolve`, `render`),
source/target format and release where known, object IDs (or source locations),
field paths, count, plain-English message, and disposition. Dispositions distinguish
preserved, retained opaque, approximated, substituted, unresolved, and dropped.
Approximation notes include method, requested tolerance, and measured or proven
error bound. Aggregation must preserve exact counts and a bounded list of examples;
report truncation identifies the affected code and remaining count.

| Severity | Meaning |
|---|---|
| `Info` | No known semantic loss, or opaque data safely retained with meaning unknown |
| `Degraded` | Content changed, approximated, substituted, unresolved, or possibly incorrect |
| `Dropped` | Named content absent from the result |

The current Rust enum is `Info`, `Warning`, `Dropped`, despite some package prose
using `Degraded`. The adapter maps `Warning` conservatively to `Degraded` and
preserves its original message. Existing free-text notes need a temporary
`legacy.unclassified` code, never speculative classification. An informational
message that describes actual loss must be promoted during the audited migration.
Validation errors are separate findings, not a fourth loss severity.

We reserve these initial stable codes (meanings never change or get reused):

| Code | Required meaning |
|---|---|
| `source.opaque_retained` | Bytes retained; semantic interpretation unavailable |
| `source.unsupported_dropped` | Identified source feature could not be retained |
| `source.recovery_applied` | Documented recovery changes interpretation; include assumptions |
| `layer.unmapped` | Layer identity retained but role unresolved |
| `geometry.approximated` | Exact carrier replaced in the output; include error bound |
| `numeric.quantized` | Target grid or unit conversion changes numeric values |
| `text.font_substituted` | Requested glyph source replaced |
| `text.variable_unresolved` | Expression retained without a reliable value |
| `resource.unresolved` | Referenced resource unavailable or disallowed |
| `resource.checksum_mismatch` | Available bytes do not match the expected checksum |
| `zone.fill_stale` | Filled result cannot be established as current |
| `rule.opaque_retained` | Rule expression retained without executable neutral semantics |
| `target.feature_dropped` | Target cannot carry a named design feature |
| `target.intent_flattened` | Editable feature becomes final geometry or text |
| `target.setting_derived` | Target setting the source does not state, taken from the design itself |
| `fidelity.invalidated` | Retained native data no longer safe after editing |
| `legacy.unclassified` | Original diagnostic retained pending code audit |

Codes identify facts, not English messages. Each code has a registered default
severity and allowed dispositions; a loss cannot be demoted to pass strict mode.
Codec-specific codes use stable namespaces, with the same registration requirement.
A transfer ledger accounts for each source record family/object as typed,
structural, retained opaque, degraded, or dropped. Unknown semantics are never
reported as verified lossless conversion. Strict mode refuses Degraded or Dropped
notes and unresolved semantic coverage, including opaque retained features.

## Extensions of our own

An extension has a name, a `version`, whether a reader must understand it (`required`), and a value.
A document that does not need one does not have it, so an older document stays valid and an older
program reads a newer document. None of these is required. All have the version `1`.

| Extension | What its value holds |
|---|---|
| `board_neutral.dimensions` | `dimensions`: each source dimension, with the graphics and the text that draw it |
| `board_neutral.title_block` | `date`, `revision`, `company`, and `comments` by their number, 1 to 9. The title is the board's `name` |
| `board_neutral.variants` | `variants`: for a `variant` of the board its `description`, and `parts` with `exclude_from_bom`, `exclude_from_position_files`, and `fields` |
| `board_neutral.pictures` | `pictures`: the `resource` with the picture file, `layer`, `part`, `position`, `scale`, and `locked` |
| `board_neutral.tables` | `tables`: columns, rows, cells, and lines of a table, with the graphics (`lines`) and `texts` that draw it |
| `board_neutral.barcodes` | `barcodes`: the kind (`symbology`), text, place, size, and settings of a barcode that is not drawn |

- A picture file is one embedded resource, `image/png` or `image/jpeg`, however many pictures show
  it. Its bytes are those of the source. Nobody has decoded it.
- `part` is the ID of a component, or `null` for a thing of the board. The `position` of a thing of a
  part is its distance from the part as the source stores it, before the part's turn, with Y up.
- A drawn table and a drawn dimension are in `graphics` and `texts` too. A writer that uses the
  record leaves those out, and first checks that they are still as the record says.
- `notes` lists the messages of the source's notes that are not true of an output with all that the
  record holds.

## Source fidelity

A source-fidelity record contains source format/release, input digest, bounded
location/length, optional retained bytes with digest, semantic object links, and
an edit-validity declaration. We retain only legally possessed data. Original
bytes are optional and count against resource limits. Retention is separate from
neutral objects and from interpretation claims.

Unchanged same-format byte replay, validated patching, and synthesized writing
are distinct reported modes. This proposal commits first to synthesized neutral
and KiCad writing, not native proprietary patching. A retained blob must never be
injected into a changed file unless the writer proves it remains valid. Cross-format
conversion may retain it as neutral side data but must report that the target did
not receive its semantics. An arbitrary blob is not an editable feature.

## Validation and hostile input

Check ID uniqueness, reference types, ownership/cycles, finite/ranged numbers,
positive dimensions, valid curve parameters/spline structure, region closure,
hole containment, stack ordering, layer spans, resource lengths/digests, rule
selectors, variant references, and transform consistency. Unknown thickness or a
font with neither a name nor a file is a finding; an export requiring either must
refuse or apply an explicit, reported derivation. A font named without its file is
a `resource.unresolved` note. `check` does not certify electrical or fabrication
correctness. Loss reports remain separate from structural validity.

We distinguish format invariants, bounds implied by available input, cumulative
resource ceilings, and algorithmic work budgets. Caller policy limits input bytes,
expanded bytes per resource and in total, retained and materialized storage,
entities, collection entries, recursion depth, output bytes, and work units.
Limits are checked before allocation or expansion, including fonts and nested
archives. Local bounds take the smaller of the codec limit and caller budget.
Limit exhaustion and uninterpretable record boundaries are structured refusals,
not a partial document labeled successful. Recoverable isolated records may be
skipped with exact notes when their boundaries and independent objects are known.
No unsafe code, panic, unchecked file arithmetic, silent repair, or hidden network
access is allowed. All formats and encodings share these guarantees.
