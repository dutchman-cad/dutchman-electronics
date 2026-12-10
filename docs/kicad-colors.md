# KiCad STEP colors (observed)

We observed these colors from kicad-cli 10.0.8 STEP exports of our own 50 x 40 mm 2-layer test board (user-like.kicad_pcb), exported with `--subst-models --no-dnp --include-soldermask --include-silkscreen --include-pads`. Nothing here comes from KiCad source; the stack-up `(color ...)` values were set in our own board file and the RGB read back from the `COLOUR_RGB` the STEP carries (sRGB 0..1, shown as hex and as the written floats). We reproduce these measurements with our own CC0 test boards.

## Solder mask color (stackup `F.Mask`/`B.Mask` `(color ...)`; silk White, finish ENIG)

| value set in file | mask front RGB | mask back RGB | silk RGB (front) | board body RGB
|---|---|---|---|---|
| Green | #476f5e (0.278, 0.437, 0.370) | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Red | #c64549 (0.778, 0.271, 0.285) | #c64549 (0.778, 0.271, 0.285) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Blue | #1277bd (0.072, 0.467, 0.741) | #1277bd (0.072, 0.467, 0.741) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Black | #343434 (0.204, 0.204, 0.204) | #343434 (0.204, 0.204, 0.204) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| White | #e3e3e3 (0.890, 0.890, 0.890) | #e3e3e3 (0.890, 0.890, 0.890) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Purple | #591271 (0.350, 0.072, 0.445) | #591271 (0.350, 0.072, 0.445) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Yellow | #cdcd00 (0.803, 0.805, 0.000) | #cdcd00 (0.803, 0.805, 0.000) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Orange | #507c69 (0.313, 0.484, 0.410) | #507c69 (0.313, 0.484, 0.410) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Pink | #507c69 (0.313, 0.484, 0.410) | #507c69 (0.313, 0.484, 0.410) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Matte Black | #507c69 (0.313, 0.484, 0.410) | #507c69 (0.313, 0.484, 0.410) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Matte Green | #507c69 (0.313, 0.484, 0.410) | #507c69 (0.313, 0.484, 0.410) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Matte Blue | #507c69 (0.313, 0.484, 0.410) | #507c69 (0.313, 0.484, 0.410) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| #33CC99 | #6fd1b8 (0.437, 0.821, 0.722) | #6fd1b8 (0.437, 0.821, 0.722) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |
| Bogus | #507c69 (0.313, 0.484, 0.410) | #507c69 (0.313, 0.484, 0.410) | #fbfbfb (0.983, 0.983, 0.983) | #adb393 (0.680, 0.701, 0.575) |

## Silkscreen color (stackup `F.SilkS`/`B.SilkS` `(color ...)`; mask Green, finish ENIG)

| value set in file | silk front RGB | silk back RGB | mask RGB (front)
|---|---|---|---|
| White | #fbfbfb (0.983, 0.983, 0.983) | #fbfbfb (0.983, 0.983, 0.983) | #476f5e (0.278, 0.437, 0.370) |
| Black | #3b3b3b (0.230, 0.230, 0.230) | #3b3b3b (0.230, 0.230, 0.230) | #476f5e (0.278, 0.437, 0.370) |
| Yellow | #e2e300 (0.886, 0.888, 0.000) | #e2e300 (0.886, 0.888, 0.000) | #476f5e (0.278, 0.437, 0.370) |
| Red | #db4d51 (0.860, 0.303, 0.318) | #db4d51 (0.860, 0.303, 0.318) | #476f5e (0.278, 0.437, 0.370) |
| Green | #4f7c69 (0.310, 0.484, 0.412) | #4f7c69 (0.310, 0.484, 0.412) | #476f5e (0.278, 0.437, 0.370) |
| Blue | #1684d1 (0.085, 0.518, 0.818) | #1684d1 (0.085, 0.518, 0.818) | #476f5e (0.278, 0.437, 0.370) |
| #FF8800 | #ffc100 (1.000, 0.757, 0.000) | #ffc100 (1.000, 0.757, 0.000) | #476f5e (0.278, 0.437, 0.370) |

## Copper finish (`(copper_finish ...)`) -> pad color

| value | pad RGB | mask front | silk front |
|---|---|---|---|
| ENIG | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| ENEPIG | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| HAL SnPb | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| HAL lead-free | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| Hard gold | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| Immersion tin | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| Immersion nickel | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| Immersion silver | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| Immersion gold | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| HT_OSP | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| OSP | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| None | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |
| User defined | none written | #476f5e (0.278, 0.437, 0.370) | #fbfbfb (0.983, 0.983, 0.983) |

## Baseline and no-flag runs

| run | pad | mask front | silk front | board body |
|---|---|---|---|---|
| baseline ((no color set, finish None)) | none written | #507c69 (0.313, 0.484, 0.410) | #ffffff (1.000, 1.000, 1.000) | #adb393 (0.680, 0.701, 0.575) |
| no --include flags (mask Green, silk White, ENIG) | (layer not exported) | (layer not exported) | (layer not exported) | #476f5e (0.278, 0.437, 0.370) |

## What the observations say

- Named choices KiCad 10.0.8 recognizes for the solder mask: Green, Red, Blue, Black, White, Purple, Yellow. Orange, Pink, "Matte ..." and a nonsense name all fell back to the default #507c69 (the same as setting no color). A custom hex such as `#33CC99` is accepted but is not written as given (#6fd1b8 came out), so custom colors are changed on the way into the STEP.
- Silkscreen: White, Black, Yellow, Red, Green, Blue are recognized; `#FF8800` came out as #ffc100 (also changed). With no silk color the STEP carries white #ffffff.
- The written mask values differ from the swatch you might expect (Green is #476f5e when named, #507c69 when unset).
- Pads (`--include-pads`): the STEP carries NO color for the pads or for any copper finish; ENIG, HAL, OSP, and the rest all give the same uncolored shape. A reader must pick the copper/finish color itself.
- Board body: with `--include-soldermask --include-silkscreen --include-pads` the body is the substrate color #adb393 (0.680, 0.701, 0.575) whatever the mask is. Without those flags the body itself takes the mask color (Green -> #476f5e; unset -> #507c69).
- Mask and silk layers are surfaces (faces), not solids, named `<board>_soldermask` (two: front and back), `<board>_silkscreen` (two) and `<board>_pad`; front and back carry the same color.
- Raw numbers: the hex above are the file's `COLOUR_RGB` values times 255 (the values read through OpenCascade's sRGB accessor equal the numbers in the file text; e.g. the board body 0.679975718802, 0.701410709185, 0.574871009914).

## Our rendering choices

We use the observed named RGB values, case-insensitively, independently on each face.
We use #507c69 for missing or unknown mask colors and #ffffff for missing or unknown
silkscreen colors, with an Info note naming unknown values.
We convert custom #RRGGBB and #RRGGBBAA colors the way the sweep below shows KiCad
does, and keep AA / 255 as mask opacity (the package's existing minimum opacity still
applies; KiCad's STEP writes the same RGB whatever AA is).

KiCad's STEP exports write no pad color. We choose gold for ENIG, ENEPIG, Immersion
gold, and Hard gold; silver for HAL SnPb, HAL lead-free, Immersion tin, Immersion
silver, and Immersion nickel; copper for OSP, HT_OSP, and None. We choose gold for
User defined or unknown finishes and add an Info note. We retain the original
finish name in the neutral model's material field and use a canonical process
name for the existing package finish handling. With no finish field we retain
the package's default gold.

We draw mask overlays, so we use the observed substrate #adb393 for the KiCad
Board part's edge. Altium retains its existing edge color.

## Custom colors (sweep)

The same board and export, with the stack-up `(color ...)` of F.Mask (silk White) or F.SilkS (mask Green) set to each custom value. We reproduce this sweep with our own CC0 test boards.

| value set in file | mask written | silk written |
|---|---|---|
| `#000000` | #000000 | #000000 |
| `#101010` | #3f3f3f | #474747 |
| `#202020` | #595959 | #636363 |
| `#333333` | #6f6f6f | #7c7c7c |
| `#404040` | #7c7c7c | #898989 |
| `#606060` | #959595 | #a5a5a5 |
| `#808080` | #aaaaaa | #bcbcbc |
| `#999999` | #b8b8b8 | #cbcbcb |
| `#A0A0A0` | #bcbcbc | #d0d0d0 |
| `#C0C0C0` | #cccccc | #e1e1e1 |
| `#CCCCCC` | #d1d1d1 | #e7e7e7 |
| `#E0E0E0` | #dadada | #f1f1f1 |
| `#F0F0F0` | #e1e1e1 | #f8f8f8 |
| `#FFFFFF` | #e7e7e7 | #ffffff |
| `#400000` | #7c0000 | #890000 |
| `#800000` | #aa0000 | #bc0000 |
| `#C00000` | #cc0000 | #e10000 |
| `#FF0000` | #e70000 | #ff0000 |
| `#004000` | #007c00 | #008900 |
| `#008000` | #00aa00 | #00bc00 |
| `#00C000` | #00cc00 | #00e100 |
| `#000040` | #00007c | #000089 |
| `#000080` | #0000aa | #0000bc |
| `#0000C0` | #0000cc | #0000e1 |
| `#33CC99` | #6fd1b8 | #7ce7cb |
| `#FF8800` | #e7af00 | #ffc100 |
| `#123456` | #43708e | #4b7d9d |
| `#33CC9980` | #6fd1b8 | #7ce7cb |
| `#33CC9900` | #6fd1b8 | #7ce7cb |

Each channel is converted on its own. Treating the file's channel `v` as linear light `x = v / 255 × k`, the written value is the standard sRGB encoding of `x` (`12.92x` up to 0.0031308, else `1.055x^(1/2.4) − 0.055`), times 255 and rounded, with `k = 0.8` for the solder mask and `k = 1` for silkscreen. That rule reproduces every row above exactly. The alpha pair does not change the written color. For named colors we use the observed values directly.
