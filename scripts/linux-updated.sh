#!/usr/bin/env bash
# An update on Linux, tried on a screen made for it: an Armarius of an older number finds the new
# one, the button is pressed, and the program is the new one. Run by the release workflow, by hand
# only (linux-updated). The older one is built with an updater key made for the trial and thrown
# away, and looks for its updates on this computer: nothing of the real key nor of the website.
#
#   bash scripts/linux-updated.sh <appimage|deb> <the older file> <the new file> <its .sig> <its version> <the folder of the pictures>
#
# The package asks for the administrator's password (pkexec); here the system is told not to ask.
# Needs xvfb, dbus, imagemagick and what scripts/linux-window.py needs.
set -euo pipefail

if [ -z "${ARMARIUS_SCREEN:-}" ]; then
  ARMARIUS_SCREEN=1 exec dbus-run-session -- xvfb-run -a -s "-screen 0 1280x820x24" bash "$0" "$@"
fi

kind=$1 older=$(realpath "$2") new=$(realpath "$3") sig=$4 version=$5 pictures=$6
here=$(dirname "$0")
work=$(mktemp -d)
said="$work/said.txt"
export ARMARIUS_DATA_DIR="$work/data" LANG=C.UTF-8
window() { python3 "$here/linux-window.py" "$@"; }

mkdir "$work/site"
cp "$new" "$work/site/new"
printf '{"version":"%s","notes":"A trial.","pub_date":"2026-12-21T00:00:00Z","platforms":{"linux-x86_64-%s":{"url":"http://localhost:8170/new","signature":"%s"}}}' "$version" "$kind" "$(cat "$sig")" > "$work/site/latest.json"
python3 -m http.server 8170 --directory "$work/site" > "$work/served.txt" 2>&1 &
trap 'pkill -f "http.server 8170" || true; pkill -x Armarius || true; echo "What the program said:"; cat "$said"; echo "What was asked for:"; cat "$work/served.txt"' EXIT

if [ "$kind" = appimage ]; then
  program="$work/Armarius.AppImage"
  cp "$older" "$program"
  chmod +x "$program"
else
  sudo apt-get install -y --allow-downgrades "$older"
  dpkg-query -W armarius
  program=Armarius
fi
"$program" > "$said" 2>&1 &
window button "Install and restart" 90
sleep 5 # (drawn after it is said)
import -window root "$pictures/update-$kind.png"
window press "Install and restart"

for _ in $(seq 60); do
  sleep 2
  if [ "$kind" = appimage ]; then cmp -s "$new" "$program" && break; else [ "$(dpkg-query -W -f '${Version}' armarius)" = "$version" ] && break; fi
done
if [ "$kind" = appimage ]; then cmp "$new" "$program"; else dpkg-query -W armarius; [ "$(dpkg-query -W -f '${Version}' armarius)" = "$version" ]; fi
echo "The $kind is now the new one."
# started again by itself, and there is nothing newer
sleep 8
pgrep -x Armarius
import -window root "$pictures/updated-$kind.png"
window read | head -20
if window button "Install and restart" 5 > /dev/null; then echo "::error::the update is still offered"; exit 1; fi
