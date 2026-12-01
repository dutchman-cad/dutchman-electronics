"""Original CC0 probe boards for KiCad's STEP circle rule; KiCad is used only to export them.

Run from the repository root with Python 3. No KiCad source or libraries needed.

Each board holds filled F.SilkS polygons on a 5 mm grid. Every polygon is a chain of
vertices on a circle (its bottom), closed by two corners 1.2 mm above the circle's top, so
the only place KiCad's STEP writer can write a circle is the chain. Neighboring polygons on
a board differ in one number: a step angle, the radius, or one vertex's offset from the
circle. The README of each board lists the cases and what KiCad 10.0.8 wrote for each
(one circle through the whole chain, or straight edges); docs/kicad-step-outline.md
explains the rules they show.
"""
import math
from pathlib import Path

out = Path("crates/kicad-pcb/tests/boards")
cc0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/"


def case(radius, steps, offsets=(), result=""):
    return dict(radius=radius, steps=steps, offsets=offsets, result=result)


# result: "circle" when KiCad 10.0.8 wrote the whole chain as one circle, "lines" when it
# wrote straight edges, or a note on which part became a circle.
boards = {
    "along": (
        "A vertex after the first three moved off the circle by a few microns.",
        [case(0.5, (12, 12, 12), (0, 0, d), "circle" if d <= 0.000338 else "lines")
         for d in (0.0002, 0.0003, 0.00032, 0.000338, 0.00034, 0.00036, 0.0004, 0.0005)]
        + [case(0.5, (12, 12, s), (0, 0, d), r)
           for s, d, r in ((6, 0.0005, "circle"), (6, 0.0007, "lines"),
                           (3, 0.0007, "circle"), (3, 0.001, "lines"),
                           (24, 0.0002, "lines"))]
        + [case(0.5, (12, s, 12), (0, 0, d), r)
           for s, d, r in ((24, 0.0005, "circle"), (24, 0.0007, "lines"),
                           (6, 0.0002, "circle"), (6, 0.0003, "lines"))]
        + [case(0.5, (12, 12, 12, 12), (0, d, 0, 0, 0), "circle over the first four vertices")
           for d in (0.00025, 0.0003)]
        + [case(0.5, (12, 12, 12, 12), (0, 0, 0, d, 0), "circle") for d in (0.00025, 0.0003)]
        + [case(0.5, (12, 12, 12, 12), (0, 0, 0, 0, d), r)
           for d, r in ((0.0005, "circle"), (0.001, "circle over the first four vertices"))],
    ),
    "chords": (
        "Chords of different lengths on one circle.",
        [case(0.8, (4, m, 4), (), "circle" if m <= 20 else "lines")
         for m in (16, 19.6, 20, 20.4, 24)]
        + [case(0.8, (m, 4, m), (), "circle" if m <= 20 else "lines")
           for m in (19.6, 20, 20.4)]
        + [case(0.7805, (9.282, 41.504, 2.151), (), "circle"),
           case(0.7805, (2.151, 41.504, 9.282), (), "lines"),
           case(0.8, (25, 5, 5), (), "circle"),
           case(0.8, (25, 4.9, 25), (), "lines"),
           case(0.8, (5, 25, 25, 25), (), "circle"),
           case(0.8, (4, 8, 16, 32), (), "circle over the first four vertices"),
           case(0.8, (32, 16, 8, 4), (), "circle over the first four vertices"),
           case(0.8, (4, 24, 20, 20), (), "line, then a circle over the last four vertices")],
    ),
    "turns": (
        "Equal and unequal steps: the turn at each vertex and the chord lengths.",
        [case(0.5, (t, t, t), (), "circle" if t < 30 else "lines")
         for t in (25, 27.5, 29, 29.8, 30, 32, 35)]
        + [case(r, (40, 40, 40), (), "circle" if r <= 0.146 else "lines")
           for r in (0.13, 0.145, 0.146, 0.147, 0.15)]
        + [case(0.08, (t, t, t), (), "circle" if t <= 46 else "lines") for t in (45, 46, 47, 50)]
        + [case(0.3, s, (), r) for s, r in (((10, 40, 10), "circle"), ((10, 40, 40), "lines"),
                                            ((40, 10, 40), "circle"), ((40, 40, 10), "lines"))]
        + [case(0.14, (45, 25, 45), (), "lines"), case(0.14, (50, 10, 50), (), "circle"),
           case(0.12, (25, 40, 25), (), "circle"), case(0.15, (25, 40, 25), (), "lines")],
    ),
}

head = '''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
(gr_rect (start 100 100) (end 150 140) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
'''

for name, (what, cases) in boards.items():
    items, lines = [], []
    for i, c in enumerate(cases):
        cx, cy = 104 + (i % 9) * 5, 104.5 + (i // 9) * 5
        r, steps = c["radius"], c["steps"]
        offsets = list(c["offsets"]) + [0] * (len(steps) + 1 - len(c["offsets"]))
        angle = sum(steps) / 2
        chain = []
        for k in range(len(steps) + 1):
            a = math.radians(angle - 90)
            rr = r + offsets[k]
            # KiCad coordinates, Y down: the circle's center is r above the chain's lowest point.
            chain.append((cx + rr * math.cos(a), cy - rr * math.sin(a)))
            if k < len(steps):
                angle -= steps[k]
        top = cy - r - 1.2
        points = [(chain[-1][0], top), (chain[0][0], top)] + chain
        xy = " ".join(f"(xy {x:.6f} {y:.6f})" for x, y in points)
        items.append(f'(gr_poly (pts {xy}) (stroke (width 0) (type default)) (fill yes) (layer "F.SilkS"))')
        moved = ", ".join(f"vertex {k + 1} {d * 1000:+.3f} um" for k, d in enumerate(offsets) if d)
        lines.append(
            f"- Polygon {i + 1}: circle center ({cx:.1f}, {cy:.1f}), radius {r} mm; "
            f"{len(steps) + 1} chain vertices, steps {', '.join(f'{s:g}' for s in steps)} degrees"
            f"{'; ' + moved + ' off the circle' if moved else ''}. KiCad wrote: {c['result']}."
        )
    (out / f"silk-arc-{name}.kicad_pcb").write_text(head + "\n".join(items) + "\n)\n")
    (out / f"silk-arc-{name}.README.txt").write_text(
        f"{cc0}\n\nOriginal synthetic board written by fixtures/kicad/silk_arc_probe.py.\n"
        "50 by 40 mm rectangle from (100,100) to (150,140); thickness 1.6 mm.\n"
        "Coordinates are KiCad page coordinates, Y down; neutral model negates Y.\n"
        f"{what}\nEach polygon is filled on F.SilkS with no stroke: its chain runs from right to\n"
        "left along the bottom of a circle, vertex 1 first, with the circle's lowest point on the\n"
        "center's vertical; two corners 1.2 mm above the circle's top close it. A vertex moved\n"
        "off the circle moves along its radius (+ outward).\n"
        "Measured with KiCad 10.0.8 STEP export on December 1, 2026.\n\n" + "\n".join(lines) + "\n"
    )
