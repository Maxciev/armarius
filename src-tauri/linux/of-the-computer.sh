#!/bin/sh
# The computer's own program of this name (xdg-open, gio, udisksctl), started without what the
# AppImage set for itself.
#
# An AppImage carries its own libraries and its own GTK, and points the system to them with some
# twenty variables. What it starts inherits them: the browser an address opens in would load the
# AppImage's libraries, made for another system, and `gio` would not find the module with which it
# ejects a disk. Even `env` and `basename` do not start with them on Ubuntu 26.04: nothing but the
# shell's own words here until they are gone. The AppImage has this file under each of those names in
# usr/lib/Armarius/of-the-computer (tauri.linux.conf.json), a folder Armarius puts first in PATH
# (`programs_of_the_computer`, in src-tauri/src/lib.rs).
unset PYTHONHOME PYTHONDONTWRITEBYTECODE GDK_BACKEND GTK_DATA_PREFIX GTK_THEME GI_TYPELIB_PATH GIO_MODULE_DIR GTK_EXE_PREFIX GTK_PATH GTK_IM_MODULE_FILE GDK_PIXBUF_MODULE_FILE
name=${0##*/}

# the list of folders in a variable, without the AppImage's; no variable when none is left
without() {
  eval "rest=\"\${$1:-}:\"" && kept=
  while [ -n "$rest" ]; do
    folder=${rest%%:*} rest=${rest#*:}
    case $folder in "" | "$APPDIR" | "$APPDIR"/*) ;; *) kept=$kept${kept:+:}$folder ;; esac
  done
  if [ -n "$kept" ]; then eval "$1=\$kept" && export "$1"; else unset "$1"; fi
}

if [ -n "$APPDIR" ]; then
  # (this folder is out of PATH with the others)
  for list in PATH LD_LIBRARY_PATH XDG_DATA_DIRS GSETTINGS_SCHEMA_DIR PYTHONPATH PERLLIB QT_PLUGIN_PATH GST_PLUGIN_SYSTEM_PATH GST_PLUGIN_SYSTEM_PATH_1_0; do
    without "$list"
  done
fi
# (an AppImage's program works from a folder inside it)
cd "${HOME:-/}" 2> /dev/null || cd /
unset APPDIR APPIMAGE ARGV0 OWD OLDPWD
exec "$name" "$@"
