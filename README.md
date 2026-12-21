# Portside

An elegant, cross-platform desktop app for [DDEV](https://ddev.com), fast, small, quiet, and built for everyone from first-time WordPress builders to hand-coding pros.

> **Status: Stage 0 (foundations).** Not ready for daily use yet. See [docs/ROADMAP.md](docs/ROADMAP.md).

## What works today (Stage 0)

- Create a site in one click: PHP, static HTML, or WordPress (with the WordPress Pack switched on).
- Add a folder you already have as a site.
- Lists your existing DDEV projects with live status.
- Start, stop, restart a site; start all / stop all / power off DDEV.
- Open the site, WP Admin and Mailpit in **your default browser** (any browser).
- Open the project folder.
- "Copy as DDEV command" for every action, with streamed command output.
- Status page: container engine (Docker context, version, installed apps), DDEV detection, and a recommended engine for your computer.
- Health page: checks DDEV, Docker, web ports, disk space, site addresses and HTTPS, with fix buttons (for example, Start Docker).
- When something fails, Portside explains why in plain English and offers a fix or Try again.
- Packs: optional features you switch on in Settings. All are off by default.
- Menu bar (macOS) / system tray (Windows, Linux) icon with quick actions.
- Show or hide Portside in the menu bar/tray and in the Dock/taskbar.
- Light / dark theme that follows your computer by default.
- Settings export and import.
- Automatic updates from GitHub Releases.

Requires DDEV and a Docker provider to be installed already. Stage 1 installs and repairs them for you, so you'll never need a terminal.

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
cd src-tauri && cargo test && cargo clippy --all-targets -- -D warnings
npm run tauri build    # build an installer for this computer
```

Project layout:

```
src/                 Svelte UI (design tokens in src/styles/tokens.css)
src-tauri/           Rust core: DDEV wrapper, engine detection, settings, tray
addons/              Portside's own DDEV add-ons (one folder each)
packs/               Built-in Packs: optional Portside features (see packs/README.md)
docs/                Product brief, roadmap, decisions, release guide
scripts/             Build helpers (icons, installer size budget)
.github/workflows/   CI and release (signed builds + auto-update manifest)
```

Releasing: see [docs/RELEASING.md](docs/RELEASING.md).

## AI disclosure

Portside is developed with the assistance of AI tools (including Anthropic's Claude) for research, planning,
code and documentation. All AI-assisted work is reviewed, tested and directed by the project maintainer,
who is responsible for what ships.

## Licence

Not yet decided. Until a licence is added, all rights are reserved.
