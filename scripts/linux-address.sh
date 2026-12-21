#!/usr/bin/env bash
# An address opened from Armarius on Linux, tried on a screen made for it: Settings › Sources, "Get
# a key". The system's xdg-open is replaced by one that writes down what it is given: the address,
# and nothing of the AppImage's own (its GTK, its modules), which a browser must not load. Run by
# the release workflow (linux-started).
#
#   bash scripts/linux-address.sh <the program>
#
# Needs xvfb, dbus and what scripts/linux-window.py needs.
set -euo pipefail

if [ -z "${ARMARIUS_SCREEN:-}" ]; then
  ARMARIUS_SCREEN=1 exec dbus-run-session -- xvfb-run -a -s "-screen 0 1280x820x24" bash "$0" "$@"
fi

program=$(realpath "$(command -v "$1")")
here=$(dirname "$0")
work=$(mktemp -d)
said="$work/said.txt"
export ARMARIUS_DATA_DIR="$work/data" LANG=C.UTF-8
window() { python3 "$here/linux-window.py" "$@"; }

mkdir -p "$ARMARIUS_DATA_DIR" "$work/library" "$work/bin"
printf '{"app":"Armarius","format":1,"id":"6f1f0f5e-0000-4000-8000-000000000071","createdAt":"2026-12-21T00:00:00Z"}' > "$work/library/armarius.json"
printf '{"importedAt":1,"libraryFolder":"%s"}' "$work/library" > "$ARMARIUS_DATA_DIR/config.json"
printf '#!/bin/sh\nenv > "%s/environment"\necho "$@" > "%s/given"\n' "$work" "$work" > "$work/bin/xdg-open"
chmod +x "$work/bin/xdg-open"

PATH="$work/bin:$PATH" "$program" > "$said" 2>&1 &
armarius=$!
trap 'kill "$armarius" 2> /dev/null || true; echo "What the program said:"; cat "$said"' EXIT
window press "Settings" 90
window press "Sources"
window press "Get a key"
for _ in $(seq 20); do [ -s "$work/given" ] && break; sleep 1; done
echo "Opened: $(cat "$work/given")"
grep -q "^https://" "$work/given"
left=$(grep -E "\.mount_|^(APPDIR|APPIMAGE|LD_LIBRARY_PATH|GTK_PATH|GTK_EXE_PREFIX|GIO_MODULE_DIR|GDK_PIXBUF_MODULE_FILE|GSETTINGS_SCHEMA_DIR)=" "$work/environment" | cut -d= -f1 | xargs || true)
if [ -n "$left" ]; then
  echo "::error::what opens the address is given the AppImage's own: $left"
  exit 1
fi
