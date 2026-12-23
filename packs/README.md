# Portside Packs

A **Pack** adds an optional feature to Portside (for example a platform Pack that adds one-click starter sites). The core app stays small and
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
  "ddevAddons": [],
  "starters": [],
  "adminLinks": {}
}
```

| Field | Rules |
| --- | --- |
| `schemaVersion` | Must be `1`. |
| `id` | Lower case letters, digits and `-`, 2 to 40 characters, starting with a letter. Must be unique. |
| `name` | 1 to 60 characters. |
| `version` | `MAJOR.MINOR.PATCH`, with an optional `-prerelease` suffix. |
| `description` | Up to 300 characters. |
| `stacks` | Project types the Pack is for, such as `laravel`, `drupal` or `any`. |
| `permissions` | What the Pack may do. Allowed now: `run-ddev`, `read-project-files`, `write-project-files`, `network`. Portside shows these before the Pack is switched on. |
| `ddevAddons` | DDEV add-ons the Pack needs, such as `ddev/ddev-redis` or an `addons/<name>` folder in this repo. Nothing is installed until the Pack is switched on. |

| `starters` | Optional. One-click starter sites for the New site dialog (see below). Needs the `run-ddev` permission. |
| `adminLinks` | Optional. Admin area path per DDEV project type, for the site card's Admin button, e.g. `{ "craftcms": "/admin" }`. |
| `adminLogin` | Optional. One-click admin login per DDEV project type (see below). |
| `siteSettings` | Optional. Settings for existing sites per DDEV project type, shown in Site settings (see below). |

### Starters

The core app only knows PHP and static HTML sites. Every other kind of site comes from a Pack, described as data:

```json
{
  "id": "laravel",
  "label": "Laravel",
  "description": "A fresh Laravel app, set up for you.",
  "login": false,
  "steps": [
    { "args": ["config", "--project-name={name}", "--project-type=laravel", "--docroot=public"], "doneWhen": ".ddev/config.yaml" },
    { "args": ["start", "-y"] },
    { "args": ["composer", "create-project", "laravel/laravel"], "doneWhen": "artisan" }
  ]
}
```

- Each step is a `ddev` command, run in the new site's folder. Only these commands are allowed:
  `config`, `start`, `restart`, `composer`, `exec`, `npm`, `yarn`, `php`, `wp`, `drush`, `artisan`, `craft`,
  `magento`, `typo3`, `console`, `import-db`, `import-files`, `add-on`.
- Placeholders: `{name}` (site name), and with `"login": true`, `{user}` and `{password}` (Portside makes and
  remembers an admin login, and hides the password in "Copy as DDEV command").
- `doneWhen` is a path inside the site folder that exists once the step has finished. Try again skips those steps.

### Starter options and login

A starter can offer choices in the New site dialog, used in its steps as `{option:<id>}`:

```json
"options": [
  { "id": "version", "label": "Version", "hint": "Latest is recommended.", "choices": ["latest", "2.1", "2.0"], "default": "latest" }
]
```

Choices may only use letters, digits, dots and dashes. Starters with `"login": true` can also use `{email}`; the person
may choose their own user name, email and password, otherwise Portside makes a login and remembers it.

### Site settings

`siteSettings` adds a choice to Site settings for sites of a project type. `read` prints the current value, `apply`
changes it with `{value}` filled in, and the optional `applyLatest` runs when the person picks `latest`. Commands
follow the same rules as admin login commands, and Portside starts the site first.

### One-click admin login

For sites Portside created with a saved admin login, a Pack can make the Admin button log the person in:

```json
"adminLogin": {
  "example": {
    "files": { "path/inside/site/login-helper.php": "files/login-helper.php" },
    "args": ["php", "login-token.php", "{user}", "{tokenHash}"],
    "path": "/?login-token={token}"
  }
}
```

- Portside makes a random single-use token, copies `files` from the Pack into the site folder (only when they
  changed), runs the `ddev` command in `args` with `{user}` and `{tokenHash}` (the token's SHA-256, in hex), then
  opens the site address plus `path` with `{token}` filled in. The token itself is never logged.
- The command must be one of `wp`, `drush`, `artisan`, `craft`, `magento`, `typo3`, `console`, `php`, `exec`.
- Needs `run-ddev`, plus `write-project-files` when there are `files`.
- Helpers should only work inside DDEV (check the `IS_DDEV_PROJECT` environment variable), accept each token
  once, and let it expire within a few minutes.

Where Portside looks:

- **Built-in Packs**: folders here in `packs/`, compiled into the app. Current: `hello` (sample), `laravel` and `wordpress`. Each adds a one-click starter; the `wordpress` Pack also adds an Admin button with one-click login.
- **Your own Packs**: `packs/<id>/pack.json` inside Portside's data folder (see Settings > Packs).

Packs are data only: Portside runs their steps itself and never loads code from a Pack into the app. Pack panels in the app arrive in a later stage.
