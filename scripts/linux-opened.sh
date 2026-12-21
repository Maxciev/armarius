#!/usr/bin/env bash
# "Open with" on Linux, tried on a screen made for it, with the package installed: the system gives
# each book format to Armarius; a book opened from the desktop goes to Armarius, whether it is
# running or not, which asks before it takes it. Run by the release workflow (linux-started).
#
#   bash scripts/linux-opened.sh <the folder of the pictures>
#
# Needs xvfb, dbus, imagemagick, zip, shared-mime-info, desktop-file-utils and what
# scripts/linux-window.py needs.
set -euo pipefail

if [ -z "${ARMARIUS_SCREEN:-}" ]; then
  ARMARIUS_SCREEN=1 exec dbus-run-session -- xvfb-run -a -s "-screen 0 1280x820x24" bash "$0" "$@"
fi

pictures=$1
here=$(dirname "$0")
work=$(mktemp -d)
said="$work/said.txt"
touch "$said"
export ARMARIUS_DATA_DIR="$work/data" LANG=C.UTF-8
trap 'pkill -x Armarius || true; echo "What the program said:"; cat "$said"' EXIT
window() { python3 "$here/linux-window.py" "$@"; }

desktop-file-validate /usr/share/applications/Armarius.desktop
cat /usr/share/applications/Armarius.desktop
for format in epub kepub kepub.epub mobi azw azw3 kfx fb2 lit djvu cbz cbr; do
  touch "$work/none.$format"
  type=$(xdg-mime query filetype "$work/none.$format")
  # (an empty file is said to be one by some systems, whatever its name: its name is what is asked)
  if [ "$type" = application/x-zerosize ]; then type=$(gio info -a standard::fast-content-type "$work/none.$format" | sed -n 's/.*fast-content-type: //p'); fi
  opens=$(xdg-mime query default "$type")
  echo ".$format is $type, opened with ${opens:-nothing}"
  if [ "$opens" != Armarius.desktop ]; then echo "::error::.$format ($type) is not opened with Armarius"; exit 1; fi
done

# a library with nothing in it, and two small books outside it
mkdir -p "$ARMARIUS_DATA_DIR" "$work/library" "$work/book/META-INF"
printf '{"app":"Armarius","format":1,"id":"6f1f0f5e-0000-4000-8000-000000000070","createdAt":"2026-12-21T00:00:00Z"}' > "$work/library/armarius.json"
printf '{"importedAt":1,"libraryFolder":"%s"}' "$work/library" > "$ARMARIUS_DATA_DIR/config.json"
printf 'application/epub+zip' > "$work/book/mimetype"
printf '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>' > "$work/book/META-INF/container.xml"
printf '<html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title></head><body><p>A lantern.</p></body></html>' > "$work/book/one.xhtml"
for title in "The First Lantern" "The Second Lantern"; do
  printf '<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">%s</dc:identifier><dc:title>%s</dc:title><dc:language>en</dc:language><dc:creator>Ada Quill</dc:creator></metadata><manifest><item id="one" href="one.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="one"/></spine></package>' "$title" "$title" > "$work/book/book.opf"
  (cd "$work/book" && zip -q -X -0 "$work/$title.epub" mimetype && zip -q -X -r "$work/$title.epub" . -x mimetype)
done

echo "== Armarius is not running"
xdg-open "$work/The First Lantern.epub" > "$said" 2>&1 &
window wait "1 book found" 90
import -window root "$pictures/opened-first.png"
window press "Yes"
window wait "The First Lantern"
find "$work/library" -name '*.epub' | grep -q "First Lantern"

echo "== Armarius is running"
gio open "$work/The Second Lantern.epub"
window wait "1 book found"
[ "$(pgrep -cx Armarius)" = 1 ]
import -window root "$pictures/opened-second.png"
window press "Yes"
window wait "The Second Lantern"
sleep 2
import -window root "$pictures/opened-both.png"
find "$work/library" -name '*.epub' | sort
