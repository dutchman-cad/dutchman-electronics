# Eagle CAM cross-check status

We have no measured CAM results yet. Repository inspection was blocked by
GitHub DNS resolution failure (`curl` exit 6); neither
`DUTCHMAN_EAGLE_BOARDS` nor `DUTCHMAN_EAGLE_GERBERS` was set.
This is an incomplete inventory, not evidence that references do not exist.
We retain all unmeasured statements in the support guide.

| Board | Pinned commit | Measurement status |
|---|---|---|
| WS2812_Breakout | `80e00a06f2763d089633d80b3d5870311750e7d3` | Blocked: repository unavailable; no measured features |
| Tiny-AVR-Programmer | `8169e041d0f3bd5092280e82d616e418fb652053` | Blocked: repository unavailable; no measured features |
| OpenLog | `140fe56ee7d3912b1d35d2c85ed2769f15572a08` | Blocked: repository unavailable; no measured features |
| Pro_Micro | `df836f3bf2955c4f1199a852f618d2ac80866d47` | Blocked: repository unavailable; no measured features |
| Qwiic_Joystick | `872ce30c7db70375220e67d78398a19f7c60b9ab` | Blocked: repository unavailable; no measured features |
| Lipo_Fuel_Gauge | `e3e707c39049de7c6ebeac7bd36e45bb6d1290e3` | Blocked: repository unavailable; no measured features |
| RedBot | `9a9ef921bd061bc5ffffa895bb10b2f56e24720d` | Blocked: repository unavailable; no measured features |
| MicroMod_Processor_Board-ESP32 | `0faa0480023b6428aa1653dea9e5e82c78e1e742` | Blocked: repository unavailable; no measured features |
| Artemis | `e1d026549109ea02264e977fc1f7b8d49bcfdfe9` | Blocked: repository unavailable; no measured features |
| Edge | `9efcf61f287932238491e4a1fd18f7a280a244c0` | Blocked: repository unavailable; no measured features |

## Comparison preparation

After independently verifying and pinning matching reference sets, we can create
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

We have no measured reader-error findings. The comparison is blocked, so this
is not evidence that the reader agrees with CAM output.
