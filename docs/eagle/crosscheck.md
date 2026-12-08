# Eagle CAM cross-check status

We have no measured CAM results yet. The inventory now records the pinned
repositories: Edge has a candidate set beside the pinned panel board; the
other nine boards have no matching published reference (see
[gerbers.tsv](../../fixtures/eagle/gerbers.tsv)). No network is required.

The empty Edge layer listing has a code-level cause: the file detector skipped
layers starting with `G75*`. Detection now accepts that header; the existing
parser handles G75 and zero OF. A complete read is still required to establish
whether the profile contains multiple contours or open fragments. We have not
established that diagnosis and do not claim an outline measurement.

The build and format check queued without running; clippy and the requested
Rust tests were refused with exit 2 because the worktree already had two
waiting jobs. The Python suite also queued. There is no built command in this
worktree, so no reader packages or geometric measurements were produced.

| Board | Pinned commit | Measurement status |
|---|---|---|
| WS2812_Breakout | `80e00a06f2763d089633d80b3d5870311750e7d3` | No matching reference; see inventory |
| Tiny-AVR-Programmer | `8169e041d0f3bd5092280e82d616e418fb652053` | No matching reference; see inventory |
| OpenLog | `140fe56ee7d3912b1d35d2c85ed2769f15572a08` | No matching reference; see inventory |
| Pro_Micro | `df836f3bf2955c4f1199a852f618d2ac80866d47` | No matching reference; see inventory |
| Qwiic_Joystick | `872ce30c7db70375220e67d78398a19f7c60b9ab` | No matching reference; see inventory |
| Lipo_Fuel_Gauge | `e3e707c39049de7c6ebeac7bd36e45bb6d1290e3` | No matching reference; see inventory |
| RedBot | `9a9ef921bd061bc5ffffa895bb10b2f56e24720d` | No matching reference; see inventory |
| MicroMod_Processor_Board-ESP32 | `0faa0480023b6428aa1653dea9e5e82c78e1e742` | No matching reference; see inventory |
| Artemis | `e1d026549109ea02264e977fc1f7b8d49bcfdfe9` | No matching reference; see inventory |
| Edge | `9efcf61f287932238491e4a1fd18f7a280a244c0` | Pending complete reader run and whole-panel measurements |

## Comparison preparation

After staging Edge with the hash-checked generator documented in
[GERBERS.md](../../fixtures/eagle/GERBERS.md), we can create
both packages with our command's `read --json --copper all --accept-overlay laminate`
options and run:

```sh
python3 tools/layer-compare/eagle_crosscheck.py --eagle-package .lane/eagle-package --gerber-package .lane/gerber-package --output .lane/eagle-crosscheck.json
```

This command is provided for future use; it has not measured a public board.
The initial helper compares copper and mask coating unions in raw package
coordinates. It reports symmetric-difference area and largest boundary distance
using our existing geometry code. Missing geometry has an unavailable distance,
never a zero distance. It neither aligns the packages nor changes the reader.

Merged copper overlays lose pad/via identities, so feature counts cannot be
recovered reliably by counting connected islands. Source-feature attribution,
rounded-pad, octagon, approximated-diameter and mask-opening rows, outline and
drill comparison remain unfinished. The standalone unique-center matcher has
synthetic coverage but is not connected to package feature extraction yet.
No per-feature or per-board measured bounds are claimed.
Text font, anchors and the 8 percent stroke approximation remain unsettled;
CAM text alone cannot establish font-box anchor fidelity. Equal mask rule
clamps also cannot establish the expansion multiplier for unequal clamps.

## Found

The Gerber set detector skipped a valid G75 header, preventing job roles from
being applied. This is fixed with a hand-written regression test, awaiting execution.
No geometric reader-error findings have been measured.
