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
here=$(dirname "$0")
PATH=${PATH#"$here:"}
XDG_DATA_DIRS=${XDG_DATA_DIRS#"$APPDIR/usr/share:"}
XDG_DATA_DIRS=${XDG_DATA_DIRS%:}
unset APPDIR APPIMAGE ARGV0 OWD
export PATH XDG_DATA_DIRS
exec "$(basename "$0")" "$@"
