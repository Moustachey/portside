# Portside Packs

A **Pack** adds an optional feature to Portside (for example the WordPress Pack). The core app stays small and
stack-neutral. Every Pack is **off by default**, and the person switches it on in Settings.

Each Pack is a folder with a `pack.json` at its root:

```json
{
  "schemaVersion": 1,
  "id": "hello",
  "name": "Hello Pack",
  "version": "0.1.0",
  "description": "One or two sentences.",
  "author": "Your name",
  "homepage": "https://example.com",
  "stacks": ["any"],
  "permissions": [],
  "ddevAddons": []
}
```

| Field | Rules |
| --- | --- |
| `schemaVersion` | Must be `1`. |
| `id` | Lower case letters, digits and `-`, 2 to 40 characters, starting with a letter. Must be unique. |
| `name` | 1 to 60 characters. |
| `version` | `MAJOR.MINOR.PATCH`, with an optional `-prerelease` suffix. |
| `description` | Up to 300 characters. |
| `stacks` | Project types the Pack is for, such as `wordpress`, `laravel` or `any`. |
| `permissions` | What the Pack may do. Allowed now: `run-ddev`, `read-project-files`, `write-project-files`, `network`. Portside shows these before the Pack is switched on. |
| `ddevAddons` | DDEV add-ons the Pack needs, such as `ddev/ddev-redis` or an `addons/<name>` folder in this repo. Nothing is installed until the Pack is switched on. |

Where Portside looks:

- **Built-in Packs**: folders here in `packs/`, compiled into the app. Current: `hello` (sample) and `wordpress` (one-click WordPress sites).
- **Your own Packs**: `packs/<id>/pack.json` inside Portside's data folder (see Settings > Packs).

Stage 0 only lists, checks and switches Packs on or off. Running Pack code arrives in a later stage.
