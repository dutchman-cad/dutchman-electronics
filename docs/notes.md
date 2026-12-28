# Reader notes

We report data we omit, values we assume, and information we retain without a
matching board-model field. The kind describes the meaning; it does not change
the note's severity (`Dropped`, `Warning`, or `Info`).

| Kind | Meaning | Example |
|---|---|---|
| Dropped geometry | We omit geometry we cannot represent or use. | `2 hidden 3D model(s) were omitted, as KiCad hides them` |
| Assumed values | We substitute a default or approximate a value or shape. | `no stack-up: default stack-up assumed; inner copper placed evenly` |
| Unsupported records | We omit records or fields we do not support. | `3 pcb_example elements omitted (not supported yet)` |
| Limits reached | We stop at a stated resource limit and report the remainder. | `embedded file(s) past the first 64 were omitted` |
| Retained information | We describe retained metadata, appearance, or interpretation. | `Circuit JSON board material: FR4; substrate uses the default FR4 appearance, and the name is not kept: a file without a material means fr4` |

We use **omitted** for data excluded from the result, retain the count and reason,
and say when a feature is not supported yet. Approximations and assumed values
keep their specific explanation: an approximation does not necessarily omit the
whole object. A counted note of the neutral
formats counts every time the same is said, such as for a pad of a footprint
that two parts use. It lists each path once, and `omitted_examples` has the
rest. We preserve the existing Altium messages because their text is
part of the frozen package manifests.

The [baseline inventory](notes-inventory.md) lists messages and dynamic fragments
by kind, with their source locations. Dynamic fields can contain record names,
counts, layer names, input messages, or detailed failure reasons; they are not a
fixed set of complete sentences. Counted helpers combine a count with the listed
fragment, and some notes combine several fragments.
