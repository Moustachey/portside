# Portside

An elegant, cross-platform desktop app for [DDEV](https://ddev.com), fast, small, quiet, and built for everyone from first-time site builders to hand-coding pros.

> **Status: early development.** Not ready for daily use yet. See the [roadmap](docs/ROADMAP.md).

## What works today

- Create a site in one click: PHP or static HTML, a custom setup, or a starter from a Pack (for example Drupal, Laravel or WordPress).
- Add a folder you already have as a site.
- Friendly first-run setup that checks and sets up what you need, with every step skippable.
- Lists your existing DDEV projects with live status.
- Start, stop, restart a site; start all / stop all / power off DDEV.
- Open the site and Mailpit in **your default browser** (any browser), plus the admin area where a Pack adds one.
- Open the project folder, follow live logs, or remove a site (database backed up first, files always kept).
- "Copy as DDEV command" for every action, with streamed command output.
- Health page: checks DDEV, Docker, web ports, disk space, site addresses and HTTPS, with fix buttons (for example, Start Docker), plus a recommended container engine for your computer.
- When something fails, Portside explains why in plain English and offers a fix or Try again.
- Packs: optional features for the platforms you use, switched on in Settings. All are off by default, and nothing platform-specific is built into the core.
- Menu bar (macOS) / system tray (Windows, Linux) icon with quick actions, including starting, stopping and opening each site (pinned sites first).
- Optional automatic backups of running sites to a folder of your choice.
- Show or hide Portside in the menu bar/tray and in the Dock/taskbar.
- Light / dark theme that follows your computer by default.
- Settings export and import (logins aren't included; your folders on each computer are kept).
- Per-site tools: snapshots, database, site settings (PHP version and limits, web server, Node.js, database version), add-ons, step debugging setup for VS Code, Cursor and PhpStorm, Git (changes, commit, pull, push, link a remote), and an optional terminal.
- Back up a site to a folder, keep notes on sites, see each site's Git branch, and run a quick action on several sites at once.
- Scratch sites that tidy themselves away after a week, unless you keep them.
- Upload a site to a server over SSH or copy one down, always seeing what changes first, with a backup on the server and one-click restore.
- Open a site on your phone or another device on your network with a QR code.
- Pull a database and files from staging or live, using DDEV's own hosting connections (`.ddev/providers`).
- Open a site's database in Adminer or phpMyAdmin, or in a database app you have.
- Site cards show when a running site's home page answers with an error (for example a 500).
- Licence keys saved once in your system keychain and added to sites, where a Pack supports it.
- A Library of files you keep (such as downloaded extensions) to install into sites, and one-click actions from Packs.
- Copy a site from another local development app into DDEV, where a Pack supports that app (the original is never changed).
- Packs can add lists and tools for existing sites, such as extensions, users and on/off settings.
- Sync settings, site notes and server details between your computers through your own cloud folder, end-to-end encrypted with your passphrase (logins and licence keys never sync).
- Suggested `.gitignore` lines for each site, from the core and from Packs.
- An optional Docker page: every container and volume, which site each belongs to, and safe actions (nothing is removed without asking).
- Compare a site with its server (PHP, database, web server, extensions) and match it in one click; time the same pages here and live.
- Before an upload, see which files changed on the server since your copy.
- A site passport (a one-page handover document) and your own action buttons.
- Optionally pause sites nobody has used for a while, to free memory and CPU.
- Preview a site at phone, tablet and laptop sizes; search Settings; hover a word like "volume" for its meaning.
- Automatic updates from GitHub Releases.

Portside can install or repair DDEV for you (no password or terminal). On Windows it can also run Docker for you in its own small Linux system, and on macOS (experimental) in its own small virtual machine, so no Docker app is needed. For now a Docker provider needs to be installed already; first-run setup will handle that too.

## Principles

- **No terminal needed.** Install it, double-click it, and Portside sorts out the technical problems for you.
- **Small core, everything else optional.** Extra features ship as add-ons you switch on.
- **Never lock you in.** Portside only uses standard DDEV config; everything keeps working with the `ddev` CLI.
- **Quiet by default.** No nags, no upsells, nothing running that you didn't ask for.
- **Native and light.** Built with [Tauri](https://tauri.app) (Rust + the system web view), not Electron.

## Development

Prerequisites: [Node.js 22+](https://nodejs.org), [Rust (stable)](https://rustup.rs), and the
[Tauri system dependencies](https://tauri.app/start/prerequisites/) for your OS.

```bash
npm install
npm run tauri dev      # run the app with hot reload
npm run check          # type-check the UI
npm test               # UI unit tests
cd src-tauri && cargo test && cargo clippy --all-targets -- -D warnings
npm run tauri build    # build an installer for this computer
```

Project layout:

```
src/                 Svelte UI (design tokens in src/styles/tokens.css)
src-tauri/           Rust core: DDEV wrapper, engine detection, settings, tray
addons/              Portside's own DDEV add-ons (one folder each)
packs/               Built-in Packs: optional Portside features (see packs/README.md)
docs/                Roadmap and release guide
scripts/             Build helpers (icons, installer size budget)
.github/workflows/   CI and release (signed builds + auto-update manifest)
```

On Windows, `scripts\dev\test-windows.cmd` runs every check, builds a debug app and smoke-tests it in a local copy of the repo (results in `%USERPROFILE%\portside-test\test-results`).

Releasing: see [docs/RELEASING.md](docs/RELEASING.md).

## Uninstalling and cleaning up

The scripts in [`scripts/cleanup/`](scripts/cleanup/) remove Portside and everything it created (app, settings,
logs, caches, downloaded tools, and the sites made in its development sandbox). They never touch your own DDEV
projects, `~/.ddev`, your container engine or Docker images. Each script shows what it will do and asks first;
add `--dry-run` (or `-DryRun` on Windows) to only preview.

- macOS: `bash scripts/cleanup/cleanup-macos.sh`
- Linux: `bash scripts/cleanup/cleanup-linux.sh`
- Windows: `powershell -ExecutionPolicy Bypass -File scripts\cleanup\cleanup-windows.ps1`

## Development sandbox and logs

Development builds keep their DDEV settings and site list in Portside's own folder (DDEV 1.25.3 or later), so
they never mix with a DDEV setup you already use. "Power off" in the sandbox only stops Portside's own sites.
Switch it in Settings > Diagnostics, or set `PORTSIDE_SANDBOX=1` or `0`.

Logs (full detail in development builds, or set `PORTSIDE_LOG=debug`):

- macOS: `~/Library/Logs/app.getportside.portside/portside.log`
- Windows: `%LOCALAPPDATA%\app.getportside.portside\logs\portside.log`
- Linux: `~/.local/share/app.getportside.portside/logs/portside.log`

Settings > Diagnostics > **Save diagnostics** writes `portside-diagnostics.txt` next to the log, ready to attach to a
bug report. It contains no passwords.

## AI disclosure

Portside is developed with the assistance of AI tools (including Anthropic's Claude) for research, planning,
code and documentation. All AI-assisted work is reviewed, tested and directed by the project maintainer,
who is responsible for what ships.

## Licence

Not yet decided. Until a licence is added, all rights are reserved.
