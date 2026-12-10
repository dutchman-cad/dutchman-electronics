# Embedded model recognition

We negotiate opaque model files with `--accept-model FORMAT`, separately for
each format. We preserve unpacked bytes and use the existing model placement;
we do not parse or convert geometry here. STEP remains implicit and always
accepted. Unknown or unaccepted files retain the existing Dropped report.

The signature checks use public format descriptions, not Altium internals:

- `sldprt`: the eight-byte Compound File Binary signature documented by
  Microsoft's public [MS-CFB specification](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/).
  We additionally require a `.sldprt` suffix, ignoring case, because CFB is a
  shared container. This identifies a candidate, not a valid SolidWorks part;
  the loader must validate it. Other CFB content renamed `.sldprt` can pass.
- `iges`: the IGES fixed-width Start section record, `S` in column 73 and a
  decimal sequence number in columns 74–80, as described in the public
  [IGES specification](https://www.nist.gov/publications/initial-graphics-exchange-specification-iges-version-53).
  Both `.igs` and `.iges` names work; recognition uses the record itself.
- `parasolid_text`: the `**ABCDEFGHIJKLMNOPQRSTUVWXYZ` text-file header
  described in public [X_T format descriptions](https://docs.fileformat.com/cad/x_t/).
  The package uses a `.x_t` suffix.

These signatures are routing hints, not full file validation. Short or unknown
signatures are rejected. We have no CC0 board demonstrating newer SolidWorks
containers, binary Parasolid (`.x_b`), or ACIS text (`.sat`) embedding. We leave
those unrecognized rather than guessing their headers or Altium storage.
There are no new dependencies or changes to Altium stream decoding.

We ask @steven-gineer for a small original CC0 board containing a simple box
made by the contributor, embedded as `.sldprt`, and equivalent boards for IGES,
Parasolid text/binary, ACIS, and newer SolidWorks containers that Altium accepts.
The README.txt should record the Altium and modeler versions, model dimensions,
units; component position and side; body offsets and rotations; and the CC0
line from CONTRIBUTING.md. We must check these before claiming coverage of
actual non-STEP embedding. Synthetic signature tests exercise the package
contract only; the existing CC0 STEP board supplies placement and board geometry.

## Reader resource limits

We refuse a board larger than 256 MiB. Altium container enumeration allows at
most 100,000 entries and at most 256 MiB of declared stream bytes in total.
This also bounds streams that maliciously share the same physical sectors. Embedded
models share a 256 MiB decompression budget: bytes produced by failed zlib
attempts also consume it. A failed model receives a Dropped note.

Circuit JSON and glTF JSON receive an allocation-free scan before tree parsing.
We allow at most 64 nested arrays/objects and 2,000,000 lexical values, counting
object keys and containers. Quoted delimiters and escaped quotes do not count as
nesting. These limits bound the parsed tree as well as recursive destruction;
the normal JSON parser still validates syntax. Board refusals are ReadError;
model failures reach the caller as errors and receive the existing model note.

KiCad s-expressions allow 64 nesting levels and 4,000,000 nodes. Coordinates
are bounded to 100,000 mm and dimensions to 10,000 mm. Embedded fonts allow
64 files, 48 MiB of base64 per file, a 32 MiB zstd window, and a shared 16 MiB
unpacked budget, including failed attempts.

Model resources allow 50 MiB per resource. OBJ allows 100,000 vertices and
triangles, 256 corners per input face, and 600,000 total input corners. STL allows
33,333 triangles. glTF allows 100,000 node visits, 128 levels, 100,000 expanded
primitives (including skipped and empty primitives), 100,000 position vertices
and faces, and 300,000 indices per accessor. WRL allows 1,000,000 tokens, 64
levels, 100,000 expanded scene visits/faces and 600,000 corners. STEP length
rewriting allows 4,000,000 tokens and 128 nested argument levels. Finite numeric
checks remain format-specific; these limits do not certify arbitrary geometry.

We exercise original CC0 fixtures with deterministic byte flips, truncations,
deletions, duplications, numeric extremes, and excessive nesting. Each reader has
a small mutation smoke test and an ignored extended campaign. Altium also has
an ignored campaign that rebuilds valid compound containers around damaged
streams, reaching record, embedded-model, and font handling. Model campaigns run
offline. A failure reports the fixture, seed, and case for reproduction.
Extended campaigns print progress for each fixture or compound stream. Setting
`MUTATION_TRACE=1` also prints each case before reading it, so the last line
identifies the input to reproduce after a process timeout or abort.
These tests are regression coverage, not proof that every possible input is safe;
process time and memory limits remain necessary for unattended campaigns.
