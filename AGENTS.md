# Zasbar

A lightweight launcher for Windows in Rust with a Slint interface. A personal alternative to
Raycast: the main goal is to use little RAM and not to depend on external programs.

## Architecture

```
ui/             looks only (.slint); colors and sizes in theme.slint
src/features/   what each utility does
src/platform/   Windows calls
src/app/        joins the three (the only one that knows Slint)
src/main.rs     startup
```

Allowed dependencies: `app` uses everything; `features` uses `platform`; `platform` uses no
other module of the project. Utilities call `platform` directly, without interfaces in between.

## Rules

1. `features/` and `platform/` do not use Slint. `ui/` holds no utility logic.
2. Every new utility is a module in `features/` that implements `Feature`. The exception is window
   management: it is a panel, not a list, so it only puts its math and its data in `features/`.
3. `unsafe` and Windows calls go only in `platform/`.
4. Every utility with logic has its test.
5. No new dependency without a reason.
6. Memory: less than 20 MB of private RAM with the window open. If it goes over, review it before
   carrying on.
7. "Extension" means a third-party plugin. What ships with Zasbar is not called that: each
   utility has its own entry in the Settings menu.
8. Apps are opened through Explorer, so they are not child processes of the launcher.
9. Every confirmation uses the dialog in `ui/dialog.slint` (Cancel and confirm), never the text of
   the row or the button. Confirm is `Theme.danger` if something can be lost and `Theme.accent`
   if not.

`tests/arquitectura.rs` checks rules 1 (the Rust part) and 3. The rest are reviewed by hand.
Do not relax that test to make a change pass: fix the change.

## Languages

All visible text is written in English inside `tr("…")` (Rust) or `@tr("…")` (Slint) and
translated in `lang/<language>/LC_MESSAGES/zasbar.po`. A test fails if a translation is missing.

## Commands

```
cargo test
cargo build --release
```

Before calling a change done, `cargo test` must pass.

## Git

Branch names, commit messages and pull request titles and descriptions are written in English.
`main` only takes changes through a pull request.
