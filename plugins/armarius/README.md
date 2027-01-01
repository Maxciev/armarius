# Armarius, for an assistant

[Armarius](https://armarius.app) is a library for your e-books, on your own computer. This plugin lets an assistant that runs on the same computer work with it: find books, say what is missing from a series, propose how to organize books, try a theme or a layout of the window, suggest what to read next.

The assistant proposes, and you decide: nothing is written in your library until you accept it in Armarius.

## Install

```
/plugin install armarius --marketplace Maxciev/armarius
```

## What you need

- **Armarius, installed on this computer**, in a version that has the connector: its Settings then have a part "Assistant". Version 0.9.3 and those before it do not have it, and the plugin starts nothing with them. The plugin holds no part of Armarius.
- **The connector turned on**: in Armarius, Settings › Assistant, "Let an assistant work with Armarius". What an assistant may read and propose is chosen there, switch by switch, and turned off there.
- **Node.js**, which starts the plugin's one file.
- **Claude Code, or Cowork with a session on your computer.** A plugin's local server is not loaded in the chat of claude.ai, of the desktop application or of a phone. For the chat of Claude Desktop, Armarius makes a file of its own: Settings › Assistant › Claude Desktop › "Make the file…".

## What the plugin runs, reads and sends

It holds one program, `server.mjs`, some hundred lines with nothing else in it. When the assistant starts:

1. It reads one file, `connector.json`, in Armarius's own data folder (`%APPDATA%\app.armarius` on Windows, `~/Library/Application Support/app.armarius` on a Mac, `~/.local/share/app.armarius` on Linux). Armarius writes there where it is, with its size and its date, for as long as its connector is on, and removes the file when you turn the connector off.
2. It starts the program that file names, as `Armarius --mcp`, and leaves the assistant and Armarius to talk. Armarius's window opens at the first question that needs it, not before. A program of another size or date than the one Armarius wrote is not started.

It looks for Armarius nowhere else, writes no file, sends nothing anywhere and fetches nothing. What Armarius itself asks the online catalogues when you have books organized is said in Armarius, and on [its website](https://armarius.app).

## When it does not start

The plugin says why in one line of the assistant's journal, a code then a few words:

- `connectorOff`: the connector is off in Armarius, or this Armarius is from before the connector. Update it, open it, and turn the connector on in Settings › Assistant. On a Mac, move Armarius to Applications first and open it from there: opened from where it was downloaded, it does not say where it is.
- `connectorNoProgram`: Armarius was never opened on this computer, is no longer where it was, or was replaced by another version since. Install it, or open it once from where it is now.
- `io`: the program is there and the system would not start it.

Two cases the plugin does not find. An Armarius that keeps its data in a folder of your choosing (`ARMARIUS_DATA_DIR`) is found only if the assistant is started with the same variable. On Linux, a data folder moved by `XDG_DATA_HOME` is found only if the assistant passes that variable on. In both, connect the assistant by the line Armarius gives in Settings › Assistant, which names the folder.

Every other code is Armarius's own; [its page on the connector](https://github.com/Maxciev/armarius/blob/main/docs/CONNECTOR.md) lists them.

## Licence

GPL-3.0-or-later, as Armarius. The source of both is at [github.com/Maxciev/armarius](https://github.com/Maxciev/armarius).
