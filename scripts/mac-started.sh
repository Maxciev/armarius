#!/usr/bin/env bash
# Tries the Mac application of a disk image, on a Mac nobody sits at: what it holds, the cover engine
# at work on both kinds of Mac, the book formats of "Open with", an assistant connected
# (scripts/connector-run.mjs), the menu and its keys. Run by the
# release workflow (.github/workflows/release.yml, the job "macos-started").
#
#   bash scripts/mac-started.sh <the disk image, .dmg> <a folder for the pictures>
#
# The application is copied into /Applications, as a person does, and started on a data folder of
# its own, on an empty library made for it. Each part stops at the first thing that is not as it
# should be, and says what was found; the others are tried all the same, and the whole fails at the
# end. The window is read and its keys are pressed through the system's own
# accessibility (System Events), which GitHub's Macs allow.
set -euo pipefail

image=$1
pictures=$2
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$pictures"
work=$(mktemp -d)
app=/Applications/Armarius.app
program="$app/Contents/MacOS/Armarius"

wrong() {
  echo "::error::$1"
  exit 1
}

mounted="$work/image"
hdiutil attach "$image" -nobrowse -readonly -mountpoint "$mounted" > /dev/null
rm -rf "$app"
cp -R "$mounted/Armarius.app" "$app"
hdiutil detach "$mounted" > /dev/null

# (in a shell of its own, so that a part that stops does not stop the others)
failed=""
part() {
  echo "== $1"
  set +e
  (
    set -e
    "$2"
  )
  local code=$?
  set -e
  if [ "$code" != 0 ]; then failed="$failed $2"; fi
}

library="$app/Contents/Frameworks/libncnn.dylib"

holds() {
  find "$app" -type f | sort
  test -f "$library" || wrong "the cover engine's library is not in the application"
  for licence in LICENCES.txt engine/ncnn-LICENSE.txt engine/openmp-LICENSE.txt engine/Real-ESRGAN-LICENSE.txt; do
    test -s "$app/Contents/Resources/$licence" || wrong "$licence is not in the application"
  done
  codesign --verify --deep --strict --verbose=2 "$app"
  otool -L "$library"
}

sharp() {
  sips -s format png -z 300 200 "$here/src-tauri/app-icon.png" --out "$work/cover.png" > /dev/null
  arch -x86_64 /usr/bin/true 2> /dev/null || softwareupdate --install-rosetta --agree-to-license
  for kind in arm64 x86_64; do
    started=$(date +%s)
    arch "-$kind" "$program" --enhance-worker "$library" "$work/cover.png" "$work/sharp-$kind.png" auto 2>&1 | grep -v "%" || true
    test -s "$work/sharp-$kind.png" || wrong "the cover engine made nothing on $kind"
    size=$(sips -g pixelWidth -g pixelHeight "$work/sharp-$kind.png" | awk '/pixel/ { printf "%s ", $2 }')
    echo "$kind: 200 300 -> $size in $(($(date +%s) - started)) s"
    test "$size" = "800 1200 " || wrong "the cover made sharp on $kind has not the size expected"
  done
  cp "$work/sharp-arm64.png" "$pictures/cover-sharp.png"
}

# Whether macOS offers Armarius for a file, and what it opens the file with when nothing is asked.
cat > "$work/offered.js" <<'JXA'
ObjC.import("AppKit");
function run([file]) {
  const url = $.NSURL.fileURLWithPath(file);
  const all = $.NSWorkspace.sharedWorkspace.URLsForApplicationsToOpenURL(url).js.map((u) => u.path.js);
  const first = $.NSWorkspace.sharedWorkspace.URLForApplicationToOpenURL(url);
  return `${all.includes("/Applications/Armarius.app") ? "offered" : "missing"}, opened by default with ${first.isNil() ? "nothing" : first.path.js}`;
}
JXA

open_with() {
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app"
  sleep 2
  formats=$(node -p "require('$here/src-tauri/tauri.conf.json').bundle.fileAssociations.flatMap((a) => a.ext).join(' ')")
  for format in $formats; do
    echo "a book" > "$work/book.$format"
    offered=$(osascript -l JavaScript "$work/offered.js" "$work/book.$format")
    echo "$format: $offered"
    case "$offered" in offered*) ;; *) wrong "macOS does not offer Armarius for a .$format file" ;; esac
  done
}

# (before the application is started for the rest: two of them would be one)
assistant() {
  node "$here/scripts/connector-run.mjs" run --app "$program" --out "$work/connector"
  cp "$work/connector/connector.md" "$pictures/"
}

part "What the application holds" holds
part "A cover made sharp, by the application itself" sharp
part "Open with" open_with
part "An assistant connected" assistant

echo "== The window"
export ARMARIUS_DATA_DIR="$work/data"
mkdir -p "$work/library" "$ARMARIUS_DATA_DIR"
echo '{"app":"Armarius","format":1,"id":"5f0c3f0e-7c1d-4d53-9d3c-6b1f0f6f7a71","createdAt":"2026-01-01T00:00:00Z"}' > "$work/library/armarius.json"
echo "{\"importedAt\":1,\"libraryFolder\":\"$work/library\"}" > "$ARMARIUS_DATA_DIR/config.json"
echo '{"watchFrequency":"off"}' > "$ARMARIUS_DATA_DIR/settings.json"
"$program" > "$work/said.txt" 2>&1 &
armarius=$!
trap 'kill "$armarius" 2> /dev/null || true; echo "What the program said:"; cat "$work/said.txt"' EXIT

events() { osascript -e "tell application \"System Events\" to tell process \"Armarius\" to $1"; }
press() { osascript -e "tell application \"System Events\" to keystroke $1"; sleep "${2:-1}"; }
picture() { screencapture -x "$pictures/$1.png" || echo "::warning::no picture of $1"; }
SECONDS=0
until [ "$(events 'count windows' 2> /dev/null || echo 0)" != 0 ]; do
  kill -0 "$armarius" 2> /dev/null || wrong "the application stopped by itself"
  [ "$SECONDS" -lt 60 ] || wrong "no window after a minute"
  sleep 1
done
echo "its window after $SECONDS s"
sleep 8
events 'set frontmost to true'
sleep 1
picture first-page

menu() {
  menus=$(events 'get name of every menu bar item of menu bar 1')
  echo "$menus"
  items() { events "get name of every menu item of menu 1 of menu bar item \"$1\" of menu bar 1"; }
  key() { events "get value of attribute \"AXMenuItemCmdChar\" of menu item \"$2\" of menu 1 of menu bar item \"$1\" of menu bar 1"; }
  for menu in Armarius Edit View Window; do echo "$menu: $(items "$menu")"; done
  has() {
    case ", $(items "$1"), " in *", $2, "*) ;; *) wrong "the menu $1 has no \"$2\"" ;; esac
    test "$(key "$1" "$2")" = "$3" || wrong "\"$2\" has the key \"$(key "$1" "$2")\", not \"$3\""
  }
  has Armarius "About Armarius" "missing value"
  has Armarius "Settings…" ","
  has Armarius "Quit Armarius" "Q"
  has Edit Undo Z
  has Edit Cut X
  has Edit Copy C
  has Edit Paste V
  has Edit "Select All" A
}

copying() {
  held() { pbpaste; }
  printf 'nothing yet' | pbcopy
  press '"f" using command down'
  press '"armarius"'
  press '"a" using command down'
  press '"c" using command down'
  test "$(held)" = "armarius" || { picture copy; wrong "copied from the search field: \"$(held)\""; }
  press '"v" using command down'
  press '"v" using command down'
  press '"a" using command down'
  press '"x" using command down'
  test "$(held)" = "armariusarmarius" || { picture paste; wrong "pasted twice, then cut: \"$(held)\""; }
  press '"v" using command down'
  events 'click menu item "Select All" of menu 1 of menu bar item "Edit" of menu bar 1' > /dev/null
  sleep 1
  printf 'nothing yet' | pbcopy
  events 'click menu item "Copy" of menu 1 of menu bar item "Edit" of menu bar 1' > /dev/null
  sleep 1
  test "$(held)" = "armariusarmarius" || { picture menu-copy; wrong "copied from the menu: \"$(held)\""; }
  picture copied
  echo "copied, pasted and cut, by the keys and by the menu"
}

settings_and_quit() {
  press '"," using command down' 3
  picture settings
  echo "a book" > "$work/A book.epub"
  open -a "$app" "$work/A book.epub"
  sleep 4
  picture opened-with
  events 'click menu item "About Armarius" of menu 1 of menu bar item "Armarius" of menu bar 1' > /dev/null
  sleep 2
  picture about
  kill -0 "$armarius" 2> /dev/null || wrong "the application stopped by itself"
  press '"q" using command down' 5
  if kill -0 "$armarius" 2> /dev/null; then wrong "the application did not quit"; fi
  echo "quit"
}

part "The menu" menu
part "Copying and pasting in a field" copying
part "Settings, a book opened, and quitting" settings_and_quit

if [ -n "$failed" ]; then
  echo "::error::not as it should be:$failed"
  exit 1
fi
