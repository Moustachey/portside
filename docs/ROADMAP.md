# Roadmap

Portside is built in stages. Each stage finishes with a round of bug fixing before the next one starts.
Plans change as we learn, so treat this as a direction, not a promise.

## Now: first alpha

- [x] Site list with live status; start, stop, restart, start all, stop all, power off
- [x] Create a site: PHP, static HTML, a custom setup (choose the project type, PHP, database, web server and web folder), or a one-click starter from a Pack (Drupal, Laravel and WordPress so far)
- [x] Finish a new site's setup later if it stopped part way (for example when Docker was stopped)
- [x] Add a folder you already have as a site
- [x] Detects operating system settings that block Docker (Windows WSL and virtualisation, macOS virtual machines, Linux docker group and service) and shows what to do first, with one-click fixes where possible
- [x] Health page with fixes in one click (start Docker, free up web ports, trust HTTPS)
- [x] Plain-English explanations when something fails, with a fix or Try again
- [x] Menu bar / system tray, light and dark themes, settings export and import
- [x] Packs: optional features, all off by default
- [x] Development sandbox (separate DDEV settings), debug logs, Save diagnostics, cleanup scripts for every OS
- [x] Automatic updates from GitHub Releases
- [x] Install or repair DDEV for you (official release, checksum-verified, no password or terminal)
- [x] First-run setup: essentials (DDEV, container engine, HTTPS), sites folder and platforms, every step skippable
- [x] Linux: install Docker Engine for you with the system's own packages (no VM, the lightest option)
- [x] Built-in engine on Windows: Docker Engine inside a Portside-managed WSL2 system (no Docker Desktop), with a switch to turn it off or remove it
- [x] Built-in engine on macOS (experimental): Docker in a Lima virtual machine, free and open source (OrbStack stays recommended for personal use)
- [x] Trusted HTTPS with the built-in engine on Windows (one Windows confirmation, no admin)
- [x] Trust HTTPS on macOS and Linux without a terminal (the system's own password window)
- [x] Live site logs (web server, PHP and database) with search
- [x] Built-in mail inbox: read the emails a site sends without leaving the app
- [x] Remove a site, with a database backup first (files are kept unless you choose to move them to the Trash)
- [x] Rename sites (the database comes along, with a snapshot kept)
- [x] Remember admin logins in the system keychain (macOS, Windows)
- [x] One-click admin login for sites Portside created (from Packs)
- [x] Open sites in the browser you choose (or your default, or one per site), and open a site in your code editor
- [x] "Where's my stuff?" for each site: files, database, snapshots, settings and mail, in plain words
- [x] Health spots a stopped Docker engine when another one is running, and names other apps' containers holding web ports
- [x] Simple and Pro modes: Pro shows DDEV commands, full output and a denser layout first (nothing is Pro-only)
- [x] Resources on the Health page: memory and CPU per site, snapshot sizes, Docker disk use (read only)
- [x] Report a problem from Settings (opens a GitHub issue with your version filled in)
- [x] Snapshots with names and notes: take, restore (saving the current database first), delete
- [x] Database: connection details, export to a file, import from a file (with a snapshot first)
- [x] Site settings without editing files: PHP, web server, Node.js, extra addresses and environment variables
- [x] Setup asks a few optional preferences (or skip to keep the defaults), then a short tour
- [x] Starters from Packs can offer choices (such as which version to install) and your own admin login
- [x] DDEV add-ons per site: browse the registry, add and remove (official first, community if you choose)
- [x] Xdebug on and off per site
- [x] DDEV's global settings without a terminal: ports, faster file syncing, usage data
- [x] Accent colours and custom CSS for Portside itself
- [x] New site from a backup (files archive plus database) and copy a site under a new name
- [x] Set up step debugging in VS Code or Cursor with one click
- [x] Find and delete old snapshots across all sites to free up space
- [x] Kits: save a site as a Kit and start new sites from it
- [x] Optional terminal inside a site (for people who want one)
- [x] Open a site's database in TablePlus, Sequel Ace, Querious, DBeaver or HeidiSQL
- [x] Command palette (Cmd+K on macOS, Ctrl+K elsewhere) and keyboard shortcuts
- [x] PHP limits per site (memory, uploads, time limit) without editing files
- [x] Keep only the newest automatic snapshots per site (optional)
- [x] Git for each site: see changes, commit, pull and push, or start a repository
- [x] Packs can add tools for existing sites: lists with actions (for example extensions and users), on/off settings, and forms with a preview
- [x] Change a site's database server version (MariaDB, MySQL), with a snapshot first
- [x] Set up step debugging in PhpStorm with one click
- [x] Link a site's Git repository to a remote and push
- [x] Packs can copy sites from other local development apps into DDEV (the original is never changed)
- [x] Windows: allow new site addresses once, instead of a permission prompt for each site
- [x] Optional snapshot when stopping a site
- [x] Library: keep files (such as downloaded extensions) and install them into sites, where a Pack supports it
- [x] Packs can add one-click actions for existing sites
- [x] Back up a site to a folder (files and database), ready for "From a backup"
- [x] Run a quick action on several sites at once
- [x] Notes on sites (searchable) and the Git branch on each site card
- [x] Pin sites to the top of the list and the tray menu; start, stop and open sites from the tray
- [x] Optional automatic backups of running sites to a folder, keeping the newest few
- [x] Health tells you when a newer DDEV is out, and updates the copy Portside installed
- [x] Licence keys: save once (in the system keychain) and add to sites, where a Pack supports it
- [x] Site cards show when a running site's home page answers with an error
- [x] Laravel Pack: quick actions (migrations, caches, seeding) and a list of routes
- [x] Environments, first step: pull a database and files from (or push to) environments set up with DDEV's own hosting connections, with a snapshot first and a typed confirmation for pushes
- [x] Open a site's database in Adminer or phpMyAdmin in your browser
- [x] Every site window (snapshots, database, Git, tools and more) from the command palette
- [x] Scratch sites: for trying something out, deleted with their files after 7 days unless you keep them
- [x] Upload a site's files to a server over SSH (preview first, never deletes on the server)
- [x] Update a site on a server with a clear list of what changes first, a backup on the server and one-click restore
- [x] Copy a site's files and database from a server into the local site (a snapshot first; Packs say how to export the database)
- [x] Git branches: switch and create, plus a check for secrets (keys, tokens, .env files) before each commit
- [x] Open a site on your phone or another computer on your network, with a QR code
- [x] Settings sync between your computers through your own cloud folder, end-to-end encrypted
- [x] Suggested .gitignore lines per site (core and Packs)
- [x] Optional Docker page: containers and volumes, which site each belongs to, and safe actions
- [x] Compare a site with its server (PHP, database, web server, PHP extensions) and match it in one click
- [x] Before an upload, see files changed on the server since your copy
- [x] Time the same pages here and live, with plain reasons for the difference
- [x] Site passport: a one-page handover document for each site
- [x] Your own actions: buttons for commands you run often
- [x] "How your site works" map in Where's my stuff
- [x] Pause sites nobody has used for a while (off by default)
- [x] Site passports include lists Packs mark, such as installed extensions
- [x] Open a site at phone, tablet and laptop sizes side by side
- [x] Find a setting by typing, and plain-English meanings for words like container, volume and snapshot
- [ ] Signed installers for macOS, Windows and Linux

## Next

- Environments: set up staging and live with a simple form, and deploy safely
- More platform Packs (starters, admin links and tools for popular frameworks and CMSs)

## Later

- Sharing sites on your network or with a public link
- Performance and resource dashboards
- A VS Code extension that works on its own and better with the app

Ideas and bug reports are welcome in [GitHub Issues](https://github.com/Moustachey/portside/issues).
