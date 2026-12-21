#!/bin/sh
# The computer's own program of this name (xdg-open, gio, udisksctl), started without what the
# AppImage set for itself.
#
# An AppImage carries its own GTK and points it, with a dozen variables, to its own modules. What it
# starts inherits them: the browser an address opens in would load the AppImage's modules, made for
# another system, and `gio` would not find the one with which it ejects a disk. The AppImage has this
# file under each of those names in usr/lib/Armarius/of-the-computer (tauri.linux.conf.json), a
# folder Armarius puts first in PATH (`programs_of_the_computer`, in src-tauri/src/lib.rs).
unset GTK_DATA_PREFIX GTK_THEME GSETTINGS_SCHEMA_DIR GI_TYPELIB_PATH GIO_MODULE_DIR GTK_EXE_PREFIX GTK_PATH GTK_IM_MODULE_FILE GDK_PIXBUF_MODULE_FILE
name=$(basename "$0")
here=$(dirname "$0")

# a list of folders (PATH, XDG_DATA_DIRS) without the AppImage's
without() {
  rest=$1: kept=
  while [ -n "$rest" ]; do
    folder=${rest%%:*} rest=${rest#*:}
    case $folder in "" | "$APPDIR" | "$APPDIR"/*) ;; *) kept=$kept${kept:+:}$folder ;; esac
  done
  printf %s "$kept"
}

# (the AppImage carries an xdg-open too, for a computer that has none)
PATH=${PATH#"$here:"}
own=$APPDIR/usr/bin/$name
if [ -n "$APPDIR" ]; then
  PATH=$(without "$PATH")
  XDG_DATA_DIRS=$(without "$XDG_DATA_DIRS")
  [ -n "$XDG_DATA_DIRS" ] || unset XDG_DATA_DIRS
fi
unset APPDIR APPIMAGE ARGV0 OWD
export PATH
if ! command -v "$name" > /dev/null && [ -x "$own" ]; then exec "$own" "$@"; fi
exec "$name" "$@"
