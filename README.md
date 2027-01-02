# Zasbar

**Website:** <https://samuglz.github.io/zasbar/>

A lightweight launcher for Windows, written in Rust. Opens apps and files from a keyboard
shortcut without wasting memory or depending on external programs.

> [!WARNING]
> Zasbar is not code-signed. When you run a downloaded copy, Windows may show
> **"Windows protected your PC"**. To continue, click **More info** and then **Run anyway**.
> Do this only if you downloaded the file from this repository.

## Features

- Search and open apps and files, with favorites
- Commands are found in English and Spanish, whatever the language of the interface
- No results? Search the text on Google or DuckDuckGo
- Actions menu (`Ctrl+K` or right click): run as administrator, show in Explorer, copy path, hide…
- Window management (`Alt+Shift+W`): halves, thirds, another screen and undo, with keyboard or
  mouse; switch window from the panel (`Ctrl+Tab`); margins, direct shortcuts and search commands;
  your own positions and multi-app layouts
- Calculator with functions, percentages and number bases; converts units, px/rem/em, dates and time zones, all offline
- Clipboard history
- Emojis and symbols
- Magnifier: a round lens that follows the cursor, visible when you share your screen
- Colors: pick any pixel of the screen, or choose one in the Color Picker and copy it as HEX, RGBA, HSL or CMYK
- To-do list
- Connector for [Claude Code](https://samuglz.github.io/zasbar/docs/guide/claude-code/): arrange windows, open apps and files, manage tasks
- Mute the microphone and the speakers
- Lock, sleep, sign out and empty the recycle bin
- Volume, dark mode, show desktop and media controls
- Open 30 pages of Windows Settings by name
- Shut down, restart and hibernate, with confirmation
- Expanded or compact mode, light or dark theme, multiple screens, English and Spanish

## Extensions

Third parties can add commands, written in JavaScript, that run in a separate process and only
reach the web domains you approve, use a program that Zasbar downloads and checks for them, or sign in to an account with OAuth. A command can show lists, Markdown pages and forms,
with its own icon and translations. See [docs/extensions.md](docs/extensions.md) and the
[GitHub example](examples/extensions/github).

The **Extension Store** command installs, updates and removes extensions published in
[zasbar-extensions](https://github.com/samuglz/zasbar-extensions), where each version is reviewed
before it is listed. What you install is exactly the reviewed commit, and you approve its domains
before it runs. Zasbar connects to GitHub when you open the store and, if the update check is on
and you installed something from it, once a day; an extension withdrawn from the store is turned off.

## Updates

Once a day Zasbar asks GitHub whether there is a newer version and, if so, shows it in the lower
left corner. Nothing is installed unless you confirm, and nothing about you is sent. You can turn
the check off in Settings, or ask at any moment with the **Check for Updates** command. A copy that was not installed opens the download page instead.

## Shortcuts

| Shortcut | Action |
|---|---|
| `Alt+Shift+Space` | Open the launcher |
| `Alt+Shift+V` | Clipboard history |
| `Win+.` | Emojis and symbols |
| `Alt+Shift+W` | Window management |
| `Ctrl+K` | Actions for the selected result (launcher open) |
| `Ctrl+,` | Settings (launcher open) |

You can change them in Settings. Every feature and key is in the [user guide](docs/guide.md).

## Installer

With [Inno Setup 6](https://jrsoftware.org/isinfo.php) and a release build:

```
ISCC /DVersion=0.1.0 installer\zasbar.iss
```

The installer is written to `target\installer`. It installs for the current user, without
administrator rights, and keeps your data when you update or uninstall.

## Build

You need [Rust](https://rustup.rs) with the Microsoft build tools (MSVC).

```
cargo build --release
```

The program is written to `target\release\zasbar.exe`. Data is stored in `%LOCALAPPDATA%\zasbar`.
The clipboard history and the passwords and sessions of extensions are encrypted for your Windows
account; the rest is plain text.

## Distribute

Every download of `zasbar.exe` must come with `LICENSE` and `THIRD-PARTY-LICENSES.txt`.
When dependencies change, regenerate the latter:

```
pwsh tools/gen_licenses.ps1
```

## Releases

Merging into `main` publishes nothing: changes add up there until the owner runs the *Release*
workflow (the *Run workflow* button, or `gh workflow run release.yml`). It builds one installer
with everything merged since the last release, publishes it once the owner approves it and then
updates the website. The last number of the version goes up, unless one of those pull requests is
labelled `release:minor` or `release:major`. If only documentation or the website changed, there
is nothing to release: run the *Website* workflow to publish them.

The release notes list those pull requests under *New features* (label `enhancement`), *Fixes*
(`bug`) and *Other changes*.

Right after making the repository public (GitHub offers these for free only on public ones; until
the first one is done, the workflow refuses to publish):

1. Create the environment `release` with the owner as required reviewer.
2. Protect `main` with a ruleset: pull requests only, the *Tests* check required, no force push,
   no deletion, no bypass, zero required approvals.
3. Create the labels `release:minor` and `release:major`.

## License

The Zasbar code is published under the [MIT license](LICENSE).

The interface uses [Slint](https://slint.dev) under its
[Royalty-free 2.0](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md)
license. Anyone redistributing Zasbar must also comply with that license, or choose another of
Slint's.

All other notices (libraries, the Inter typeface and emoji data) are in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
