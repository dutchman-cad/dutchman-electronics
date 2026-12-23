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

## Reading time on large boards

`crates/dutchman-electronics/tests/large_boards.rs` holds two kinds of timing test.

- `largest_board_of_each_format_reads_within_ten_seconds` is ignored by default. It reads the
  largest test board of each format (Altium, KiCad, Eagle, Circuit JSON, IPC-2581, a Gerber set,
  and an ODB++ archive), prints the read time and the neutral model's item counts, and fails when
  any read takes more than 10 seconds. We run it on a release build:

  ```sh
  cargo test --release -p dutchman-electronics --test large_boards -- --ignored --nocapture
  ```

- The synthetic tests build KiCad, Circuit JSON, and Eagle boards of 20,000 items of each kind
  (pads, vias, holes, tracks, and a pour or zone over them) in memory and require a read under 2
  seconds. A build without optimizations gets 20 seconds, since it runs about ten times slower;
  a loop that is quadratic in the items misses both limits by far.

The Gerber reader gives each drill hit the net of the copper it touches through a grid of the
copper objects (`crates/gerber/src/net_index.rs`) instead of comparing every drill with every
object. A unit test matches 20,000 drills against 20,000 copper objects in under 2 seconds. The old
comparison compared every pair, so a large set reached its limit of 50 million checks and left the
remaining nets unnamed. The grid keeps that limit, but spends it only on copper near each hole.
