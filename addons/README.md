# Portside DDEV add-ons

Portside's own DDEV add-ons live here, **one folder per add-on** (e.g. `addons/ddev-wordpress/`).
Each folder is a complete DDEV add-on with `install.yaml` at its root, so it also works without the app.

How they're installed: `ddev add-on get` expects an add-on at a repo root, so CI will package each folder as
its own release asset (`<addon>-vX.Y.Z.tar.gz`) and Portside installs it with
`ddev add-on get <release tarball URL>`. Versions are tagged per add-on (e.g. `ddev-wordpress/v1.0.0`).

Planned (all optional, off by default): WordPress, Network (LAN/VM access), Dumps, Media Proxy,
Performance Dashboards, Visual Diff, A11y Check. Start new add-ons from DDEV's official
[add-on template](https://github.com/ddev/ddev-addon-template).
