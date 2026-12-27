# gg-mini

Colors a wired SteelSeries Apex Pro Mini by on-board profile, with SteelSeries GG closed.

| Slot | Profile | Color |
|---|---|---|
| 1 | Office | orange |
| 2 | FN Build | green |
| 3 | FN NoBuild | yellow |
| 4 | Office B | orange |
| 5 | Office C | orange |

No color uses blue light, because the blue LEDs under eight keys of this keyboard are failing.

SteelSeries + Z switches profiles on the keyboard itself. The keyboard reports the new slot over USB, and `gg-mini.exe` answers with one color frame. It sleeps the rest of the time.

- **On start:** it selects slot 1, because the keyboard cannot be asked which slot is active. After a reconnect it selects the last slot it saw.
- **Saved profiles:** it has no code that writes them.
- **Input:** it does not read, send or hook key presses.
- **Firmware:** it stops at anything other than 1.19.7, the version the protocol was captured on.
- **Log:** `%LOCALAPPDATA%\gg-mini\log.txt`.
- **Quit:** end `gg-mini.exe` in Task Manager. Close it before opening SteelSeries GG.

GitHub Actions builds the exe on every push to `main` (artifact `gg-mini`).

The USB protocol comes from [websteel-pages](https://github.com/riotw/websteel-pages/blob/main/PROTOCOL.md) (0BSD).
