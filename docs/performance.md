# Large-board conversion

We measure the release `dutchman-electronics read` command, including these stages: parsing;
board and plating STEP generation, overlays, package files, and the JSON reply.
We disable model downloads and accept laminate overlays. We use three separate
processes per measured board and report median elapsed time and peak resident
memory. CPU time helps distinguish computation from scheduling delays. These
numbers measure package creation, not SolidCraft's later solid construction.

We generate repeatable inputs with the `stress` example:

```sh
cargo run --release -p dutchman-electronics --example stress -- --generate large-inputs
```

Both inputs are original CC0 test boards: 160 × 100 mm, 1.6 mm thick, six copper
layers, 2,000 rectangular SMT pads (0.8 × 0.6 mm), 10,000 track pieces, 500 through
vias (0.7 mm copper, 0.3 mm drill), and 300 labels. The KiCad input has 9,000
straight segments and 1,000 arcs, plus a 158 × 84 mm saved copper fill. Circuit
JSON uses 10,000 straight segments and a 158 × 98 mm poured plane with 2,000
quadrant gaps leaving 0.2 mm cross spokes around the vias. The generator contains
every coordinate, with no random seed, external models, or external programs.
The example's test checks the imported counts and the relief-gap count.

`stress --profile <file>` reports parsing, substrate STEP, and format-specific
overlay times separately. We also time geometry stages temporarily when locating
hotspots; those timers are absent from production code.
