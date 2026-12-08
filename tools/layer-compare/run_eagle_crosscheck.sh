#!/usr/bin/env bash
# Run on the build host with the two pinned fixture roots set. No downloads.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${DUTCHMAN_EAGLE_BOARDS:?set the pinned Eagle board root}"
: "${DUTCHMAN_EAGLE_GERBERS:?set the pinned CAM root}"
work="$PWD/.lane/eagle-crosscheck"
mkdir -p "$work"
python="${EAGLE_CROSSCHECK_PYTHON:-$HOME/harness/venv-lc/bin/python}"
export TMPDIR="$PWD/.lane"
export PYTHONDONTWRITEBYTECODE=1
buildq run dutchman "$PWD" -- cargo build -p dutchman-electronics --bin dutchman-electronics --example eagle-read-geometry
"$python" tools/layer-compare/eagle_crosscheck.py --stage-edge "$DUTCHMAN_EAGLE_GERBERS" --output "$work/gerbers"
board=$("$python" - <<'PY'
import csv, hashlib, os
from pathlib import Path
with open('fixtures/eagle/boards.tsv') as source:
    row = next(r for r in csv.reader(source, delimiter='\t') if r[0] == 'Edge')
p = Path(os.environ['DUTCHMAN_EAGLE_BOARDS']) / (row[0] + '.brd')
if hashlib.sha256(p.read_bytes()).hexdigest() != row[4]:
    raise ValueError('Edge board hash mismatch')
print(p)
PY
)
# buildq normally uses the worktree's target directory; honor CARGO_TARGET_DIR too.
target="${CARGO_TARGET_DIR:-target}"
command="$target/debug/dutchman-electronics"
reader="$target/debug/examples/eagle-read-geometry"
"$command" read "$board" --out "$work/eagle-package" --json --copper all --accept-overlay laminate > "$work/eagle-read.json"
"$command" read "$work/gerbers/edge-roles.gbrjob" --out "$work/gerber-package" --json --copper all --accept-overlay laminate > "$work/gerber-read.json"
"$reader" "$board" > "$work/eagle-package/read-geometry.json"
"$reader" "$work/gerbers/edge-roles.gbrjob" > "$work/gerber-package/read-geometry.json"
"$python" tools/layer-compare/eagle_crosscheck.py --eagle-package "$work/eagle-package" --gerber-package "$work/gerber-package" --output "$work/result.json"
