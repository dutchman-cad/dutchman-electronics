#!/usr/bin/env python3
"""Compare our CC0 test-board package overlays with a reference STEP."""
import argparse
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

# Provisional Altium mapping. Each entry selects package overlay kinds and sides.
# No Altium naming or file-layout assumptions: update after inspecting --dump-tree.
BAND_MAPPING = (
    ("copper", "top"), ("copper", "bottom"), ("copper", "inner"),
    ("mask", "top"), ("mask", "bottom"),
    ("silkscreen", "top"), ("silkscreen", "bottom"),
)
BAND_TOLERANCE = 0.00001  # mm; much smaller than the separation between coats


def band_layers(manifest):
    bands = []
    for overlay in manifest.get("overlays", []):
        kind, side = overlay["kind"], overlay["side"]
        if (kind, side) not in BAND_MAPPING or "finish" in overlay or not overlay["areas"]:
            continue
        z, thickness = overlay["z"], overlay.get("thickness") or 0.0
        if not math.isfinite(z) or not math.isfinite(thickness) or thickness < 0:
            raise ValueError("invalid package layer height")
        lo, hi = (z - thickness, z) if side == "bottom" else (z, z + thickness)
        key = (kind, side, overlay["name"] if side == "inner" else 0)
        bands.append((key, lo, hi))
    return bands


def classify_band(zmin, zmax, bands):
    """Match both ends, so adjoining coats cannot claim each other's solids.

    Flat sheets must match a flat package band. Ambiguity fails explicitly.
    """
    matches = {key for key, lo, hi in bands
               if abs(zmin - lo) <= BAND_TOLERANCE and abs(zmax - hi) <= BAND_TOLERANCE}
    if len(matches) > 1:
        raise ValueError(f"ambiguous Z band {zmin:g}..{zmax:g}: {sorted(matches)}")
    return next(iter(matches), None)


def gerber_cell(row):
    check = row.get("gerber_reference")
    if check is None:
        return "-"
    if check["result"] == "ERROR":
        return "ERROR: " + check["error"]
    if check.get("cause"):
        return f"{check['result']}: {check['cause']} (reference {check['ref_area']:.6f} mm², package {check['mod_area']:.6f} mm²)"
    area, distance = check.get("area_diff_pct"), check.get("hausdorff_mm")
    area = "-" if area is None else f"{area:.6f}"
    distance = "-" if distance is None else f"{distance:.6f}"
    return f"{check['result']} ({area} %, {distance} mm)"


def table(results):
    def cell(value):
        return str(value).replace("|", "\\|").replace("\n", " ")
    def number(value):
        return "-" if value is None else f"{value:.6f}"
    with_gerber = any("gerber_reference" in row for result in results
                      for row in result.get("rows", []))
    lines = ["| board | layer | reference mm² | package mm² | area diff % | Hausdorff mm | result | Gerber reference | details |",
             "|---|---|---|---|---|---|---|---|---|"]
    if not with_gerber:
        lines[0] = lines[0].replace(" Gerber reference |", "")
        lines[1] = "|---|---|---|---|---|---|---|---|"
    def append(fields):
        if not with_gerber:
            del fields[7]
        lines.append("| " + " | ".join(map(cell, fields)) + " |")
    for result in results:
        for row in result.get("rows", []):
            fields = [result["board"], row["layer"], number(row.get("ref_area")),
                      number(row.get("mod_area")), number(row.get("area_diff_pct")),
                      number(row.get("hausdorff_mm")), row["result"], gerber_cell(row), row.get("cause", "")]
            append(fields)
        for note in result.get("notes", []) + ([result["error"]] if "error" in result else []):
            append([result['board'], '-', '-', '-', '-', '-', 'ERROR', '-', note])
        if not result.get("rows") and not result.get("notes") and "error" not in result:
            append([result['board'], '(no layers)', '-', '-', '-', '-', 'EMPTY', '-',
                    'No comparable geometry'])
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("layers", "body", "packages"), default="layers")
    parser.add_argument("--altium-top-origin", action="store_true", help="body mode: translate reference Z by package board top height")
    parser.add_argument("--ref-package", type=Path, help="second package (reference), for --mode packages")
    parser.add_argument("board", nargs="?", type=Path)
    parser.add_argument("--package", type=Path)
    parser.add_argument("--ref-step", type=Path)
    parser.add_argument("--classifier", choices=("altium", "kicad"))
    parser.add_argument("--dump-tree", action="store_true")
    parser.add_argument("--batch", type=Path, help="recursively find .PcbDoc and .kicad_pcb files")
    parser.add_argument("--packages", type=Path, help="batch packages: <directory>/<board stem>/manifest.json")
    parser.add_argument("--references", type=Path, help="batch references: <directory>/<board stem>.step")
    parser.add_argument("--markdown", type=Path)
    parser.add_argument("--json", type=Path)
    parser.add_argument("--kicad-cli", default="kicad-cli")
    args = parser.parse_args()
    if args.altium_top_origin and args.mode != "body":
        parser.error("--altium-top-origin requires --mode body")
    if args.dump_tree and not args.ref_step:
        parser.error("--dump-tree requires --ref-step")
    if not args.dump_tree and not args.batch and (not args.board or not args.package):
        parser.error("supply a board and --package, or --batch")
    if args.batch and (not args.packages or not args.references or args.board):
        parser.error("--batch requires --packages and --references, without a positional board")
    if args.mode == "packages" and (not args.ref_package or args.batch):
        parser.error("--mode packages requires --ref-package and a single board")
    if args.mode == "body" and not args.ref_step and not args.batch:
        parser.error("--mode body requires --ref-step")
    try:
        import geometry
    except ImportError as error:
        parser.exit(2, f"Geometry dependencies unavailable: {error}. See tools/layer-compare/README.md.\n")
    if args.dump_tree:
        print(geometry.dump_tree(str(args.ref_step)))
        return 0
    boards = sorted(p for p in args.batch.rglob("*") if p.suffix.lower() in (".pcbdoc", ".kicad_pcb")) if args.batch else [args.board]
    if not boards or len({p.stem for p in boards}) != len(boards):
        parser.error("batch must contain boards with unique stems and cannot be empty")
    results = []
    for board in boards:
        package = args.packages / board.stem if args.batch else args.package
        reference = args.references / (board.stem + ".step") if args.batch else args.ref_step
        classifier = args.classifier or ("kicad" if board.suffix.lower() == ".kicad_pcb" else "altium")
        try:
            with tempfile.TemporaryDirectory(prefix="layer-compare-") as work:
                if args.mode == "packages":
                    results.append(geometry.compare_packages(str(board), str(package), str(args.ref_package)))
                    continue
                if reference is None:
                    if classifier != "kicad":
                        raise ValueError("Altium comparisons require --ref-step")
                    reference = Path(work) / "reference.step"
                    from kicad_fixtures import export_command
                    subprocess.run(export_command(args.kicad_cli, board, reference),
                                   check=True, capture_output=True, timeout=900)
                if args.mode == "body":
                    results.append(geometry.compare_bodies(str(board), str(package), str(reference), args.altium_top_origin))
                else:
                    results.append(geometry.compare_layers(str(board), str(package), str(reference), classifier))
        except Exception as error:
            results.append({"board": board.stem, "error": str(error), "rows": []})
    output = table(results) if args.mode != "body" else ""
    if args.mode != "layers":
        import bodies
        output += bodies.table(results)
    print(output, end="")
    if args.markdown:
        args.markdown.write_text(output, encoding="utf-8")
    if args.json:
        args.json.write_text(json.dumps(results, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    return 2 if any(r.get("error") or r.get("notes") for r in results) else int(any(row["result"] != "PASS" for r in results for row in r.get("rows", []) + r.get("body_rows", [])))


if __name__ == "__main__":
    sys.exit(main())
