# Portside roadmap (summary)

Each stage ends with a hardening gate (bug fixes only) and must meet its exit test before the next starts.

| Stage | Name | Status |
|---|---|---|
| 0 | Foundations | **In progress** |
| 1 | Core MVP, "it just works" (alpha) | Not started |
| 2a | Builder (beta) | Not started |
| 2b | Developer (beta) | Not started |
| 3 | v1.0 public launch | Not started |
| 4 | Pro power | Not started |
| 5 | Teams & cloud | Not started |
| 6 | Ecosystem & extras | Not started |

## Stage 0 checklist

- [x] Tauri 2 + Svelte 5 app shell
- [x] Menu bar / tray icon with quick actions
- [x] Dock / taskbar show-hide (never both hidden)
- [x] Close-window behaviour (keep running / quit)
- [x] DDEV wrapper: `ddev list -j`, version, start/stop/restart/start-all/stop-all/poweroff with streamed output
- [x] Finds DDEV/Docker outside the shell PATH (Homebrew on Intel + Apple silicon, Docker apps, Windows)
- [x] Engine detection (Docker context, version, installed providers)
- [x] Engine recommendation rules (brief §4.0) with a "Recommended engine" card on the Status page
- [x] Sites view explains when Docker isn't running instead of showing "No sites yet"
- [x] Runs on desktops without tray support (falls back to the taskbar)
- [x] Design tokens + System/Light/Dark theme
- [x] Settings store, export/import
- [x] Auto-updater wired to GitHub Releases
- [x] CI (3 OSes) + release workflow (macOS universal, Windows, Linux, updater manifest)
- [x] Installer size budget check
- [ ] Updater signing key created and added to repo secrets (owner)
- [ ] First tagged release installs and auto-updates on the Intel Mac (owner test)
- [ ] macOS signing/notarisation (Apple Developer account) (owner)
- [ ] Engine adapter spikes: built-in engine (Lima on macOS, WSL2 distro on Windows)
- [x] Pack manifest (`pack.json`), loader with checks, Hello Pack, on/off in Settings (all off by default)
- [ ] Pack runtime: Pack UI panels and DDEV add-on installs (Stage 1)
- [ ] Licence decision; trademark check; getportside.app registered

**Exit test:** a signed build installs on the Intel Mac, Windows and Linux, and starts/stops a DDEV site; installer ≤ 20 MB.
