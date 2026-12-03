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
units, component position and side, body offsets and rotations, and the CC0
line from CONTRIBUTING.md. We must check these before claiming coverage of
actual non-STEP embedding. Synthetic signature tests exercise the package
contract only; the existing CC0 STEP board supplies placement and board geometry.
