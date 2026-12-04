"""Re-save our CC0 stack-up probes in KiCad 10.0.8 and check STEP copper Z bands.

Run with KiCad's Python module and OCP, shapely and numpy installed. Pass an output
folder as the first argument. The original text fixtures are never overwritten.
We use KiCad only as a program; no KiCad source is read.
"""
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/layer-compare"))
import geometry
import pcbnew


def near(actual, expected):
    assert abs(actual - expected) <= 0.001, (actual, expected)


def main():
    assert pcbnew.Version() == "10.0.8", pcbnew.Version()
    version = subprocess.check_output(["kicad-cli", "--version"], text=True).strip()
    assert version == "10.0.8", version
    output = Path(sys.argv[1]).resolve()
    output.mkdir(parents=True, exist_ok=True)
    rows = []
    for n, thickness, ds in [
        (4, 0.8, [0.1, 0.2, 0.2]),
        (6, 0.8, [0.04, 0.06, 0.08, 0.1, 0.08]),
        (4, 2.4, [0.3, 1.3, 0.5]),
        (6, 2.4, [0.12, 0.34, 0.56, 0.66, 0.28]),
    ]:
        stem = f"stackup-{n}layer-{str(thickness).replace('.', 'p')}"
        original = ROOT / "crates/kicad-pcb/tests/boards" / (stem + ".kicad_pcb")
        saved = output / original.name
        board = pcbnew.LoadBoard(str(original))
        assert board is not None
        board.Save(str(saved))
        step = output / (stem + ".step")
        subprocess.run([
            "kicad-cli", "pcb", "export", "step", "--force",
            "--include-tracks", "--include-inner-copper", "--include-zones",
            "-o", str(step), str(saved),
        ], check=True)
        ref = geometry.c.Step(str(step))
        bodies = [geometry.bbox(ref.shape(c)) for top in ref.free()
                  for c in ref.children(top)
                  if geometry.c.label_name(c) == stem + "_PCB"
                  or geometry.c.label_name(ref.referred(c)) == stem + "_PCB"]
        print(f"{stem}: body bounds {bodies}", flush=True)
        assert len(bodies) == 1, bodies
        near(bodies[0][2], 0)
        near(bodies[0][5], thickness - 0.16)
        layers, _ = geometry.ref_layers(str(step), stem)
        copper = sorted((v["zmin"], v["zmax"]) for k, v in layers.items()
                        if k[0] == "copper")
        expected = [(-0.07, 0.0)]
        z = 0.0
        for d in reversed(ds):
            z += d
            expected.append((z, z + 0.07))
            z += 0.07
        print(f"{stem}: copper Z bands {copper}", flush=True)
        assert len(copper) == n, (copper, expected)
        for actual, wanted in zip(copper, expected):
            for a, b in zip(actual, wanted):
                near(a, b)
        rows.append(dict(board=stem, version=version, body=bodies[0],
                         copper=copper, expected=expected))
    (output / "measurements.json").write_text(json.dumps(rows, indent=2) + "\n")


if __name__ == "__main__":
    main()
