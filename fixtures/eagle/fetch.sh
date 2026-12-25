#!/usr/bin/env bash
# Downloads the openly licensed Eagle test boards listed in boards.tsv, each pinned to a
# commit, into a folder outside the repository, and refuses any file whose SHA-256 differs.
# Nothing downloaded is run. Usage: fetch.sh [DIR]
# DIR defaults to $DUTCHMAN_EAGLE_BOARDS, else ~/.cache/dutchman-electronics/eagle-boards.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=${1:-${DUTCHMAN_EAGLE_BOARDS:-$HOME/.cache/dutchman-electronics/eagle-boards}}
mkdir -p "$dir"
sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
urlpath() { printf '%s' "$1" | sed -e 's/%/%25/g' -e 's/ /%20/g'; }
status=0
while IFS=$'\t' read -r name repo commit path sum license; do
  [ "$name" = name ] && continue
  out="$dir/$name.brd"
  if [ -f "$out" ] && [ "$(sha256 "$out")" = "$sum" ]; then continue; fi
  tmp="$out.part"
  # GitHub now and then answers 503 for a while, so try for up to five minutes a file.
  curl -fsSL --retry 8 --retry-max-time 300 -o "$tmp" "https://raw.githubusercontent.com/$repo/$commit/$(urlpath "$path")"
  got=$(sha256 "$tmp")
  if [ "$got" != "$sum" ]; then
    echo "fetch.sh: $name: SHA-256 $got, expected $sum; refused" >&2
    rm -f "$tmp"; status=1; continue
  fi
  mv "$tmp" "$out"
done < "$here/boards.tsv"
exit $status
