# gg-mini

Colors a wired SteelSeries Apex Pro Mini by on-board profile, with SteelSeries GG closed.

| Slot | Profile | Color |
|---|---|---|
| 1 | Office | orange |
| 2 | FN Build | green |
| 3 | FN NoBuild | yellow |
| 4 | Office B | white |
| 5 | Office C | orange |

Only white uses blue light, because one keyboard has failing blue LEDs under eight keys.

SteelSeries + Z switches profiles on the keyboard itself. The keyboard reports the new slot over USB, and `gg-mini.exe` answers with one color frame.

While Fortnite is the window in front, it selects FN Build. Tabbing out or closing the game selects Office. SteelSeries + Z still works: if you pick FN NoBuild in the game, tabbing back in returns to it until Fortnite is restarted.

If TPFanControl is installed, it is closed while you play Fortnite, so the BIOS controls the fan. It is opened again when the game closes or has been in the background for 30 seconds, in its second smart mode (`Level2`, labelled Quiet here). It is closed with its own "End program" command, which gives the fan back to the BIOS first. It is never killed. When gg-mini starts, it selects that mode and has TPFanControl add its tray icon again, because the icon goes missing when TPFanControl starts before the taskbar.

When Fortnite comes to the front, the plugged-in power mode becomes Balanced. When it closes or has been in the background for 30 seconds, it becomes Best power efficiency. The battery power mode and energy saver are never changed.

- **On start:** it selects slot 1, because the keyboard cannot be asked which slot is active. After a reconnect it selects the last slot it saw.
- **Saved profiles:** it has no code that writes them.
- **Fortnite:** it sleeps until Windows reports a window switch, then looks for the game's name in the Windows process list. Only while the game is open behind another window does it look every 3 seconds, to notice it closing. It never opens the game's process.
- **Input:** it does not read, send or hook key presses.
- **Firmware:** it stops at anything other than 1.19.7, the version the protocol was captured on.
- **Log:** `%LOCALAPPDATA%\gg-mini\log.txt`.
- **Startup:** nothing in the app registers it with Windows. Add `gg-mini.exe` to `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. A second copy closes itself.
- **Quit:** click the tray icon and choose "Quit gg-mini". Quit it before opening SteelSeries GG.

GitHub Actions builds the exe on every push to `main` (artifact `gg-mini`).

The USB protocol comes from [websteel-pages](https://github.com/riotw/websteel-pages/blob/main/PROTOCOL.md) (0BSD).
