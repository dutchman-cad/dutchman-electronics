# Manifest size: proposal for review

A dense board can produce a `manifest.json` larger than the 16 MiB (16,777,216 bytes) that the package loader accepts, and the loader then refuses the whole package. This note measures where the bytes go and proposes how to stay under the limit. It is a proposal only; nothing here changes the package contract yet.

## What we measured

We ran `dutchman-electronics read <board> --out <dir> --no-downloads` (release 0.4.0, default options) on our four largest CC0 test boards and on a dense four-layer board (100 × 60 mm, about 700 vias, 300 parts) that is not in the repository. For each manifest we counted:

- **file**: the bytes as written;
- **compact**: the same JSON written again with no whitespace between tokens;
- **overlays**: the compact bytes of the `overlays` field, and how much of that is their `areas`;
- **3 decimals**: compact bytes with every number rounded to 3 decimal places;
- **repeated rings**: compact bytes of point rings that appear more than once in the overlays, counting every copy after the first.

| Board | File | Compact | Overlays (areas) | 3 decimals | Repeated rings |
|---|---:|---:|---:|---:|---:|
| Dense four-layer board (not in the repository) | 20,524,401 | 5,555,755 | 5,424,096 (5,421,832) | 4,384,769 | 991,026 |
| `altium-pcbdoc/tests/boards/all-features.PcbDoc` | 3,629,093 | 995,579 | 962,860 (960,596) | 746,352 | 141,483 |
| `altium-pcbdoc/tests/boards/dense-board.PcbDoc` | 2,915,364 | 803,998 | 772,514 (770,250) | 606,268 | 138,814 |
| `kicad-pcb/tests/boards/k10-all-features.kicad_pcb` | 1,260,800 | 382,244 | 375,619 (373,875) | 297,834 | 36,506 |
| `kicad-pcb/tests/boards/embedded-font.kicad_pcb` | 98,836 | 30,966 | 30,258 (29,755) | 24,223 | 61 |

What the numbers say:

1. **Whitespace is about three quarters of every manifest.** Written compactly, the 20.5 MB manifest is 5.6 MB, a third of the limit. On the four test boards the compact form is 24% to 31% of the file.
2. **Overlay areas are almost all of the rest:** 97% to 98% of the compact bytes on every board. Parts, notes, and models together are under 3%.
3. **Rounding to 3 decimals** saves a further 21% to 25% of the compact bytes.
4. **Repeated rings** are 10% to 18% of the compact bytes on the larger boards, and almost none on the small one.

## Proposals, in order

| Proposal | Saving on the dense board | Loader change |
|---|---|---|
| Write the manifest compactly | 20.5 MB to 5.6 MB (73%) | None: it is the same JSON. |
| Round coordinates to 3 decimals | A further 1.2 MB (21%) | None in syntax. Geometry moves by at most 0.0005 mm, so a narrow gap or hole can close; the writer must check for that and note anything it drops. |
| Move each overlay's areas into its own file | The manifest keeps only 0.13 MB; the bytes move, not shrink | A new, negotiated package version: the loader reads named area files with bounded size, rejects missing files and paths outside the package, and refuses inline and file areas together. |
| Share repeated rings by reference | 1.0 MB (18%) | A ring table and references, with bounds checks. The same outline at two heights is two pieces of material, so rings are shared, never removed. |

We propose the first now: it needs no loader change, brings the measured board far under the limit, and leaves the manifest a valid JSON file of the same content. The JSON the `read` command prints should be written the same way.

Separate area files are the lasting fix for boards larger still, because the manifest limit then stops depending on copper complexity; each area file still needs its own documented limit. Rounding and shared rings are smaller savings with geometry risks, and we would take them only if a real board still comes close to the limit after the first two.

## How to repeat the measurement

```sh
dutchman-electronics read crates/altium-pcbdoc/tests/boards/all-features.PcbDoc --out out --no-downloads
python3 - out/manifest.json <<'EOF'
import json, sys
raw = open(sys.argv[1], 'rb').read()
m = json.loads(raw)
size = lambda v: len(json.dumps(v, separators=(',', ':')))
print(len(raw), size(m), size(m['overlays']))
EOF
```

The same script with every number passed through `round(x, 3)` gives the 3-decimal column. Repeated rings were counted by collecting every list of three or more `[x, y]` points in the overlays and summing the compact size of each extra copy.
