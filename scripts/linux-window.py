#!/usr/bin/env python3
"""Armarius's window on Linux, read and pressed as a screen reader does (AT-SPI), for the trials of
the release workflow: linux-opened.sh and linux-updated.sh.

    python3 scripts/linux-window.py wait "<text>" [seconds]   until the window shows this text
    python3 scripts/linux-window.py button "<button>" [seconds]   until it has this button
    python3 scripts/linux-window.py press "<button>" [seconds]
    python3 scripts/linux-window.py read                      all that the window says

Needs a desktop session's bus, python3-gi, gir1.2-atspi-2.0 and at-spi2-core. Fails, with what the
window said, when the text or the button does not come within the seconds (60).
"""

import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402


def nodes():
    desktop = Atspi.get_desktop(0)
    waiting = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
    while waiting:
        node = waiting.pop(0)
        if node is None:
            continue
        yield node
        try:
            waiting[:0] = [node.get_child_at_index(i) for i in range(min(node.get_child_count(), 500))]
        except Exception:  # (gone since it was listed)
            continue


def said(node):
    try:
        words = node.get_name() or ""
        if node.is_text():
            text = node.get_text_iface()
            words += "\n" + (Atspi.Text.get_text(text, 0, Atspi.Text.get_character_count(text)) or "")
        return words
    except Exception:
        return ""


def button(name):
    for node in nodes():
        try:
            if node.get_role() in (Atspi.Role.PUSH_BUTTON, Atspi.Role.BUTTON) and (node.get_name() or "").strip() == name:
                return node
        except Exception:
            continue
    return None


def pressed(name):
    try:
        return button(name).get_action_iface().do_action(0)
    except Exception:  # (not there, or gone since)
        return False


def main():
    what, wanted = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else ""
    if what == "read":
        print("\n".join(dict.fromkeys(line for node in nodes() for line in said(node).splitlines() if line.strip("\ufffc \t"))))
        return 0
    until = time.time() + float(sys.argv[3] if len(sys.argv) > 3 else 60)
    while time.time() < until:
        if what == "wait" and any(wanted in said(node) for node in nodes()):
            print(f"The window says: {wanted}")
            return 0
        if what == "button" and button(wanted):
            print(f"The window has the button: {wanted}")
            return 0
        if what == "press" and pressed(wanted):
            print(f"Pressed: {wanted}")
            return 0
        time.sleep(1)
    print(f"::error::The window never had: {wanted}")
    sys.argv = [sys.argv[0], "read"]
    main()
    return 1


sys.exit(main())
