#!/usr/bin/env bash
# Pictures of the AppImage's dialog, in English and German, on a virtual screen:
#
#   scripts/installers/linux-screenshots.sh <AppImage> <output folder>
#
# Needs xvfb-run, zenity and ImageMagick. A missing picture is written to screenshots.txt and
# never fails the build; the install checks do that.
set -u

installer=$(readlink -f "$1")
mkdir -p "$2"
out=$(cd "$2" && pwd)
report="$out/screenshots.txt"
: > "$report"
for tool in xvfb-run zenity import; do
  if ! command -v "$tool" > /dev/null; then
    echo "Dialog pictures unavailable: $tool is missing." | tee -a "$report"
    exit 0
  fi
done

for look in en_US de_DE; do
  picture="$out/dialog-$look.png"
  # LC_CTYPE stays C.UTF-8, which every system has; LANG alone chooses the language.
  env -u XDG_DATA_HOME -u DUTCHMAN_USER_DIR -u LC_ALL -u LC_MESSAGES \
    HOME="$out/home-$look" LANG="$look.UTF-8" LC_CTYPE=C.UTF-8 \
    APPIMAGE_EXTRACT_AND_RUN=1 GSK_RENDERER=cairo \
    timeout 60 xvfb-run -a -s "-screen 0 800x500x24" bash -c '
      "$1" &
      pid=$!
      sleep 10
      if kill -0 "$pid" 2>/dev/null; then
        import -window root "$2"
        kill "$pid"
      fi' _ "$installer" "$picture"
  if [[ -s $picture ]]; then
    echo "Dialog $look: captured; inspect the picture." >> "$report"
  else
    echo "Dialog $look: no picture on this runner." >> "$report"
  fi
done
cat "$report"
