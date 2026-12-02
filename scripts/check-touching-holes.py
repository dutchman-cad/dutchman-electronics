#!/usr/bin/env python3
"""We check our CC0 slot fixtures with two independent STEP readers.

Usage: check-touching-holes.py MODULE SOLIDCRAFT_CLI CADMPEG OUTPUT [EXPORTED_STEPS]
We run this through buildq work mode, because CAD imports are heavy jobs.
We can also check the model-test solids saved with DUTCHMAN_HOLE_STEP_DIR.
"""
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys

module, solidcraft, cadmpeg = sys.argv[1:4]
output = Path(sys.argv[4]).resolve()
output.mkdir(parents=True, exist_ok=True)
results = []


def check_step(step, label, count, expected_volume=None):
    package = step.parent
    part = step.stem
    check = subprocess.run([cadmpeg, "check", "--json", str(step)],
                           check=False, capture_output=True, text=True)
    (package / f"{part}.cadmpeg.json").write_text(check.stdout)
    if check.returncode:
        raise RuntimeError(f"{label}: cadmpeg failed: {check.stdout} {check.stderr}")
    report = json.loads(check.stdout)
    if report.get("status") != "ok":
        raise RuntimeError(f"{label}: cadmpeg rejected the STEP: {report}")
    saved = package / f"{part}.sc"
    for reader, source in (("step", step), ("reopened", saved)):
        if reader == "reopened":
            subprocess.run([solidcraft, "run", "--in", str(step), "--save", str(saved), "--quiet"], check=True)
        target = package / f"{part}.{reader}.json"
        subprocess.run([solidcraft, "eval", "--in", str(source), "--json-out", str(target)], check=True)
        report = json.loads(target.read_text())
        errors = [t["error"] for t in report.get("timeline", []) if t.get("error")]
        bodies = report.get("bodies", [])
        if errors or len(bodies) != count:
            raise RuntimeError(f"{label}/{reader}: {errors}, {len(bodies)} bodies; expected {count}")
        if any(not b.get("closed") or b.get("volume_mm3", 0) <= 0 for b in bodies):
            raise RuntimeError(f"{label}/{reader}: an open or empty body: {bodies}")
        volumes = [b["volume_mm3"] for b in bodies]
        if expected_volume is not None and abs(sum(volumes) - expected_volume) > 0.001:
            raise RuntimeError(f"{label}/{reader}: volume {sum(volumes)}, expected {expected_volume}")
        results.append({"case": label, "reader": reader, "bodies": len(bodies), "volumes_mm3": volumes})
        (output / "results.json").write_text(json.dumps(results, indent=2) + "\n")


for name in ("overlap", "turned-overlap", "edge-touch", "point-touch"):
    board = Path("crates/kicad-pcb/tests/boards") / f"k10-holes-{name}.kicad_pcb"
    package = output / name
    subprocess.run([module, "read", str(board), "--out", str(package), "--json"],
                   check=True, stdout=subprocess.DEVNULL)
    removed = 3 + math.pi / 4 if "overlap" in name else 4 + math.pi / 2
    check_step(package / "board.step", name + "/board", 1, 1.51 * (1500 - removed))
    count = 2 if name == "point-touch" else 1
    check_step(package / "plating.step", name + "/plating", count)

if len(sys.argv) > 5:
    wall = 0.025
    lens = 0.5 * math.acos(0.9) - 0.45 * math.sqrt(1 - 0.9**2)
    # We derive these volumes in the corresponding Rust tests and fixture READMEs.
    expected = {
        "round-point-board": (1, 1.6 * (1500 - math.pi / 2)),
        "square-point-board": (1, 1.6 * (1500 - 8)),
        "slot-point-board": (1, 1.6 * (1500 - 4 - math.pi / 2)),
        "round-island-board": (2, 1.6 * (1500 - 3 * math.pi / 4 + 3 * lens)),
        "square-island-board": (2, 616),
        "top-blind-island-board": (1, 628),
        "bottom-blind-island-board": (1, 628),
        "shared-square-lining": (1, (8 - 3.95 * 1.95) * 1.6),
        "square-island-lining": (2, 1.6 * (24 * wall + (2 * math.pi - 8) * wall**2)),
    }
    paths = sorted(Path(sys.argv[5]).glob("*.step"))
    if not paths:
        raise RuntimeError("We received no exported model-test STEP solids")
    for source in paths:
        package = output / "model-tests" / source.stem
        package.mkdir(parents=True, exist_ok=True)
        target = package / source.name
        shutil.copy2(source, target)
        count, volume = expected.get(source.stem, (source.read_text().count("MANIFOLD_SOLID_BREP("), None))
        if source.stem.startswith("rotated-slot-lining-"):
            count = 1
            volume = 1.6 * (3 + math.pi / 4 - (3 * 0.95 + math.pi * 0.475**2))
        check_step(target, source.stem, count, volume)
print(json.dumps(results, indent=2))
