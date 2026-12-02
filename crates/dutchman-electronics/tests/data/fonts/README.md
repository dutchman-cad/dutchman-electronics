We retain sampled STEP rings from KiCad 10.0.8 exports of our original CC0
embedded-font-probe board in embedded-font-probe-step.json. Coordinates are
millimeters with Y up. The reference harness samples circles to a 0.0005 mm
chord tolerance. The file preserves the 105 source text positions and styles;
we compare both directions at 0.001 mm without changing reference limits.
See docs/kicad-embedded-font-probes.md for the measurement procedure.

We use the regular and bold fonts already embedded in the CC0 board; their
separate license remains in crates/kicad-pcb/tests/boards/LICENSE-DejaVu.txt.
The italic tests need no installed font. No KiCad source was consulted.
