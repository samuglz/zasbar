# User guide

Zasbar waits in the tray. Press `Alt+Shift+Space`, type, and press `Enter`. `Esc` goes back to
the previous view, or closes the window.

## Global shortcuts

These work from any application.

| Shortcut | Opens |
|---|---|
| `Alt+Shift+Space` | The launcher |
| `Alt+Shift+V` | Clipboard history |
| `Win+.` | Emojis and symbols |
| `Alt+Shift+W` | Window management |

You can change them in **Settings → Shortcuts** or in the section of each tool. The to-do list,
the magnifier, the system actions and every window command have no shortcut
until you give them one.

![The Shortcuts settings](images/shortcuts.png)

## Launcher

Type to search apps, files and commands at once. Commands are found by their English and Spanish
names, whatever the language of the interface. When nothing matches, you can search the text on
Google or DuckDuckGo. What you open most comes first.

| Key | Action |
|---|---|
| `↑` `↓` | Move through the results |
| `Enter` | Open or copy |
| `Ctrl+K` or right click | All the actions for the selected result |
| `Ctrl+Shift+Enter` | Run as administrator |
| `Ctrl+Shift+F` | Add to or remove from favorites |
| `Ctrl+Alt+C` | Copy the path |
| `Alt+Shift+C` | Copy the name |
| `Ctrl+Shift+,` | Settings of the selected command |
| `Ctrl+,` | Settings |
| `Esc` | Back, or close |

The actions menu can also show a file in Explorer, forget how often you open something, hide a
result and uninstall an app. Hidden results can be shown again in **Settings → General**.

![The launcher with apps, commands and a file](images/launcher.png)

![The actions menu of a result](images/launcher-actions.png)

## Calculator

Type in the search box and press `Enter` to copy the result. It works offline.

| You type | You get |
|---|---|
| `(2+3)*4`, `2^10`, `sqrt(625)`, `max(3, 5, 1)` | Math |
| `200+15%`, `20% off 80`, `750 as % of 3000` | Percentages |
| `255 to hex`, `0b1010 to dec`, `10 to base 7` | Number bases |
| `10 km to mi`, `23 c to f`, `5 gb to mb`, `100 km/h to mph` | Unit conversions |
| `12m`, `70 kg`, `2 gal` | The usual conversion of that unit |
| `12px`, `1.5rem` | Pixels and rem/em |
| `days until 25 dec`, `35 days ago`, `today + 2 months` | Dates |
| `time in tokyo`, `5pm london in madrid` | Time zones |

Spanish works too: `10 km a millas`, `hace 1 semana`, `32% de 5`.

![A calculation and its result](images/calculator.png)

## Window management

`Alt+Shift+W` opens a panel that moves the window you were using.

| Key | Action |
|---|---|
| `Q` `E` `Z` `C` | Corners |
| `A` `D` | Left and right side |
| `W` `X` | Top and bottom |
| `S` | Center |
| `Enter` | Maximize; press again for almost maximized |
| `H` `V` | Full width, full height |
| `+` `-` | Make larger or smaller |
| `←` `→` `↑` `↓` | Push to that edge |
| `Tab`, `Shift+Tab` | Next or previous screen |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next or previous window |
| `Backspace` | Undo |
| `G` | Save this position |
| `L` | Save the layout of all visible windows |
| `Ctrl+K` | All the actions |

Press the same letter again to go through other sizes. You can also draw the window by dragging
on the grid, which goes from 2 × 2 up to 12 × 6 or 8 × 8 cells.

The commands (Left Half, First Third, Next Screen and so on) can be typed in the launcher too,
and so can the names of your saved positions and layouts. In **Settings → Windows** you choose the
grid, the margins and whether minimized windows appear when switching, and give commands a direct
shortcut.

A layout also opens the apps that are closed. If an app moved to a new version folder since you
saved it, Zasbar looks for it there, and tells you when it can't find it.

![The window management panel](images/windows.png)

## Clipboard history

`Alt+Shift+V` lists what you copied. `Enter` pastes it into the window you came from and
`Shift+Del` deletes it. It keeps text only, stored on your computer
and encrypted for your Windows account; you can turn it off or clear it in **Settings → Clipboard**.

![The clipboard history](images/clipboard.png)

## Emojis and symbols

`Win+.` opens the panel. Move with the arrows, press `Enter` to paste and `Ctrl+P` to choose a
category. The actions menu also copies the emoji or its `:code:`. Columns and skin tone are in
**Settings → Emojis**.

![The emoji panel](images/emojis.png)

## To-do list

Open **Todo List**, write a task and press `Enter` to add it. `Enter` on a task checks or unchecks
it, and `Shift+Del` deletes it.

![The to-do list](images/todo.png)

## Magnifier

Run **Magnifier** to get a round lens that follows the cursor; clicks go through it. `Ctrl` and the
mouse wheel change the zoom (2× to 5×) and `Esc` closes it. It also appears when you share your
screen.

![The Magnifier settings](images/magnifier.png)

## Colors

Their shortcuts are in **Settings → Colors**.

### Pick a color

Run **Pick Color from Screen** to get a round view of the pixels under the cursor, enlarged 12×, with the
one you point at framed; `Ctrl` and the mouse wheel change the zoom (6× to 30×). A click copies its
code, such as `#3A7BD5`, without reaching the window below; `Esc` or the right button cancel. With HDR or Night light on, the code may differ
slightly from the one the program uses. It cannot hold back clicks on windows run as administrator.

### Color Picker

Run **Color Picker** to open a panel: drag over the square for saturation and brightness, and along
the bars for hue and opacity. Each format has a button to copy it: HEX, RGBA, HSL and CMYK (CMYK has
no opacity).

![The color picker panel](images/colors.png)

| Keys | What they do |
|---|---|
| Arrows | Move over the square; with `Shift`, bigger steps |
| `Ctrl` + left and right | Hue |
| `Ctrl` + up and down | Opacity |
| `1` to `4` | Copy that format |

## System actions

| Action | What it does |
|---|---|
| **Toggle Microphone Mute**, **Toggle Speaker Mute** | Mutes or unmutes |
| **Lock** | Locks the session |
| **Sleep** | Suspends the computer, at once |
| **Volume Up**, **Volume Down** | Moves the volume by 10 |
| `volume 30` | Sets the volume to that percentage |
| **Toggle Dark Mode** | Switches Windows and its apps between light and dark |
| **Show Desktop** | Minimizes every window; run it again to bring them back |
| **Play or Pause**, **Next Track**, **Previous Track** | Controls what is playing |
| **Open Recycle Bin** | Opens it in Explorer |
| **Sign Out** | After confirming |
| **Empty Recycle Bin** | Deletes its files for good, after confirming |
| **Shut Down**, **Restart**, **Hibernate** | After confirming |

Lock, Sleep, Sign Out, Shut Down, Restart and Hibernate appear when you start typing their name. You can give
any of them a shortcut in **Settings → System Actions**.

![Confirmation before restarting](images/system.png)

### Windows Settings pages

Type at least three letters of a page, such as “bluetooth” or “sound”, and press `Enter` to open it
in Windows Settings. In English or in your language, after the apps.

- **Screen and sound:** Display, Sound, Volume Mixer, Night Light
- **Connections:** Wi-Fi, Bluetooth, VPN, Network & Internet, Mobile Hotspot
- **System:** Storage, Power & Battery, Notifications, About This PC
- **Apps:** Installed Apps, Default Apps, Startup Apps
- **Personalization:** Background, Colors, Themes, Taskbar
- **Devices:** Printers & Scanners, Mouse, Keyboard, Cameras
- **Account and privacy:** Sign-in Options, Privacy & Security, Microphone Privacy
- **Others:** Date & Time, Language & Region, Windows Update

Turn them off in **Settings → System Actions**.

## Files

Zasbar searches by name in your user folder. In **Settings → Files** you choose other folders,
exclude names or extensions, include hidden files or turn file search off.

![The Files settings](images/files.png)

## Extensions

Run **Extension Store** to install, update and remove extensions. Each version is reviewed before
it is listed, and you approve the web domains it can reach. `Enter` opens an extension's page: its
description, commands and README, with what it can access, its author and version on the side. If it
has screenshots, `←` and `→` move between them. To make your own, see
[Writing Zasbar extensions](https://samuglz.github.io/zasbar/docs/extensions/).

![The Extension Store](images/extensions.png)

![The page of an extension in the store](images/extension-page.png)

## Appearance, language and startup

In **Settings** you can choose light or dark theme, expanded or compact window, the screen where
Zasbar appears, English or Spanish, and whether it starts with Windows.

![The General settings](images/appearance.png)

## Claude Code

[Claude Code](https://claude.com/claude-code) can use Zasbar through a connector (an MCP server) built
into the program. Register it once, in PowerShell:

```powershell
claude mcp add --scope user zasbar -- "$env:LOCALAPPDATA\Programs\Zasbar\zasbar.exe" --mcp
```

Then ask for things like “put the editor on the left and the browser on the right”, “apply my
*Work* layout” or “add a task: call the bank”.

| It can | It cannot |
|---|---|
| List windows, move them, apply saved layouts | Shut down, restart, lock or sleep |
| Search and open apps | Empty the recycle bin |
| Search files and open folders, documents, images and videos | Run programs or scripts from a path |
| Read and add tasks | Read the clipboard history |
| Show the magnifier and the search bar (with Zasbar running) | |

What Claude Code reads this way (window titles, file names, tasks) is sent to the model, like the
rest of the conversation. The connector only runs while Claude Code is using it; updating Zasbar
closes it, so reconnect it with `/mcp` afterwards.

## Updates

Once a day Zasbar asks GitHub whether there is a newer version and shows it in the lower left
corner; nothing is installed unless you confirm. **Check for Updates** asks at once. After
updating, Zasbar opens by itself to tell you it is ready.

The same daily check turns off any extension that has been withdrawn from the store. With **Check
for updates** off in Settings, that only happens when you open the **Extension Store**.

![A new version in the lower left corner](images/updates.png)
