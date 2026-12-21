#!/usr/bin/env bash
# Starts Armarius on a screen made for it, on a Linux without one, and keeps a picture of its first
# page. Run by the release workflow (.github/workflows/release.yml, the job "linux-started").
#
#   bash scripts/linux-started.sh <the program> <the picture, .png>
#
# The data folder is new: the page is the one a newcomer sees. Fails, with what the program said,
# when it stops by itself or when nothing is drawn within a minute and a half: a page has hundreds
# of colours (the edges of its letters), an empty window or an empty screen a handful.
# Needs xvfb, dbus and imagemagick. With ARMARIUS_WAYLAND=1, the screen holds a Wayland desktop
# (weston, needed too) and the program is given nothing else to draw on, as on most of today's.
set -euo pipefail

if [ -z "${ARMARIUS_SCREEN:-}" ]; then
  # again, inside a screen of the window's size and a desktop session's bus
  ARMARIUS_SCREEN=1 exec dbus-run-session -- xvfb-run -a -s "-screen 0 1280x820x24" bash "$0" "$@"
fi

program=$1
picture=$2
work=$(mktemp -d)
said="$work/said.txt"
export ARMARIUS_DATA_DIR="$work/data"

on=()
if [ -n "${ARMARIUS_WAYLAND:-}" ]; then
  # (a plain ground and no bar: whatever has colours is the program's)
  printf '[shell]\nbackground-color=0xff202020\npanel-position=none\n[keyboard]\n[core]\nidle-time=0\n' > "$work/weston.ini"
  export XDG_RUNTIME_DIR="$work/run"
  mkdir -m 700 "$XDG_RUNTIME_DIR"
  weston --config="$work/weston.ini" --backend=x11 --renderer=pixman --width=1280 --height=820 --socket=armarius > "$work/weston.txt" 2>&1 &
  for _ in $(seq 20); do [ -S "$XDG_RUNTIME_DIR/armarius" ] && break; sleep 1; done
  if [ ! -S "$XDG_RUNTIME_DIR/armarius" ]; then cat "$work/weston.txt"; echo "::error::no Wayland desktop"; exit 1; fi
  on=(env -u DISPLAY -u GDK_BACKEND WAYLAND_DISPLAY=armarius XDG_SESSION_TYPE=wayland)
fi
"${on[@]}" "$program" > "$said" 2>&1 &
armarius=$!
trap 'kill "$armarius" 2> /dev/null || true; echo "What the program said:"; cat "$said"' EXIT

colours=0
while [ "$SECONDS" -lt 90 ]; do
  sleep 2
  if ! kill -0 "$armarius" 2> /dev/null; then
    echo "::error::$program stopped by itself"
    exit 1
  fi
  import -window root "$picture"
  colours=$(identify -format %k "$picture")
  if [ "$colours" -gt 200 ]; then break; fi
done
if [ "$colours" -le 200 ]; then
  echo "::error::$program drew nothing in $SECONDS seconds ($colours colours on the screen)"
  exit 1
fi
# drawn: a moment more, for the covers and the typefaces
sleep 5
import -window root "$picture"
echo "$program: its first page drawn after $SECONDS seconds, $(identify -format '%wx%h, %k colours' "$picture")"
