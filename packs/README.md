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
| `siteTools` | Optional. Lists with actions for existing sites per DDEV project type, shown under Tools (see below). |
| `siteActions` | Optional. One-click actions for existing sites per DDEV project type, shown under Tools (see below). |
| `licenceKeys` | Optional. Licence keys people save once and add to sites, per DDEV project type (see below). |
| `libraryInstall` | Optional. Ways to install a file from the Library into a site per DDEV project type (see below). |
| `serverPull` | Optional. How to copy a site's database from an SSH server, per DDEV project type (see below). |
| `importSources` | Optional. Other local development apps whose sites can be copied into new DDEV sites (see below). |
| `gitignore` | Optional. Lines to suggest for a site's `.gitignore`, per DDEV project type: each `["pattern", "why"]`, shown in the Git window. |
| `siteForms` | Optional. Small forms with a preview for existing sites per DDEV project type, shown under Tools (see below). |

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

For on/off style settings, `applyValues` gives a command per choice instead of `apply`, and `readMatch` turns the
output of `read` into a choice: the first rule whose `contains` text appears in the output wins (an empty `contains`
matches anything, so it works as a fallback).

```json
{
  "id": "debug",
  "label": "Debug mode",
  "choices": ["on", "off"],
  "read": ["php", "show-debug.php"],
  "readMatch": [{ "contains": "1", "value": "on" }, { "contains": "", "value": "off" }],
  "applyValues": { "on": ["php", "debug.php", "on"], "off": ["php", "debug.php", "off"] }
}
```

### Site tools

`siteTools` adds a tab under a site's More > Tools. `list` must print a JSON array of objects. `key` names the field
that identifies a row, `columns` pick the fields to show, and each action runs a command with `{row.<field>}` filled
in. An action can be limited to rows where a field `equals` (or `notEquals`) a value, ask a `confirm` question first,
or set `"login": true` to log in to the admin area as that row's user (needs `adminLogin`). The optional `add` shows a
text box whose value fills `{input}`.

```json
"siteTools": {
  "example": [{
    "id": "extensions",
    "label": "Extensions",
    "list": ["console", "extension:list", "--format=json"],
    "key": "name",
    "columns": [{ "field": "name", "label": "Name" }, { "field": "status", "label": "Status" }],
    "actions": [{ "id": "enable", "label": "Enable", "args": ["console", "extension:enable", "{row.name}"],
                  "when": { "field": "status", "equals": "disabled" } }],
    "add": { "label": "Install", "placeholder": "Name", "args": ["console", "extension:install", "{input}"] }
  }]
}
```

Add `"passport": true` to a list to include it (as a table of its columns) in the site passport a person can save
from More. Don't mark lists of people, such as users.

### Site forms

`siteForms` adds a form tab under Tools. Each input's value fills `{<input id>}` in `preview` (a dry run whose
output is shown) and `apply`. When there's a preview, Apply is only available after it. `"snapshotFirst": true`
takes a database snapshot before applying, so the change can be undone from Snapshots.

Values from rows and text boxes can't contain spaces or start with `-`, so they can't add options to a command.
Lists, tools and forms need `run-ddev`, and their commands follow the same rules as admin login commands. Changes
run as jobs, with a "Copy as DDEV command".

### Quick actions and the Library

`siteActions` adds one-click actions under Tools > Quick actions. Each runs its `steps` (commands, in order) after
starting the site, with an optional `confirm` question and `snapshotFirst`.

`libraryInstall` lets people install files from Portside's Library (files they keep on their computer, such as
downloaded extensions) into a site. `{file}` in `args` is the file's path inside the web container; `extensions`
says which files it works for. Portside copies the file into the site, runs the command, then removes the copy.

```json
"siteActions": { "example": [{ "id": "clear-cache", "label": "Clear caches", "steps": [["console", "cache:clear"]] }] },
"libraryInstall": { "example": [{ "id": "module", "label": "Install as module",
                                  "args": ["console", "module:install", "{file}"], "extensions": [".zip"] }] }
```

Both need `run-ddev`, and their commands follow the same rules as admin login commands.

### Licence keys

`licenceKeys` lets people save a licence key once (in the system keychain where there is one) and add it to any
site under Tools > Licences. `apply` uses `{key}` exactly once and can't be `exec`; the key is hidden as
`LICENCE_KEY` in commands Portside shows or logs. Use a quiet option where the command would print the value.

```json
"licenceKeys": { "example": [{ "id": "pro-extension", "label": "Pro Extension",
                               "apply": ["console", "config:set", "PRO_LICENCE", "{key}", "--quiet"] }] }
```

### Copying from servers

`serverPull` lets Portside copy a site's database from an SSH server the person added. `dbExport` runs on the server
in the site's folder (`{path}`) and must print a SQL dump; it can't contain quotes, `;`, `|`, `&`, `$` or backticks.
`after` runs locally once the dump is imported (`{siteUrl}` is the local address). `neverSync` lists files that are
never uploaded or downloaded, such as a config file with each place's own database details.

```json
"serverPull": { "example": { "dbExport": "php export-db.php --path={path}", "after": [["console", "cache:clear"]],
                             "neverSync": ["config/local.php"] } }
```

### Copy sites from other apps

`importSources` adds "From <label>" to the New site window. Portside looks in `folder` (starting with `~/`, the home
folder) for site folders that contain `files`, copies those files into a new site, imports the newest `.sql` or
`.sql.gz` in `databaseDir` if there is one, sets the DDEV `projectType`, then runs the `after` commands (`{siteUrl}`
is the new site's address). The other app's site is only read, never changed. Needs `read-other-apps` and `run-ddev`.

```json
"importSources": [{
  "id": "example-app",
  "label": "Example App",
  "folder": "~/Example Sites",
  "files": "app/public",
  "databaseDir": "app/sql",
  "projectType": "php",
  "after": [["php", "fix-settings.php", "{siteUrl}"]]
}]
```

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

- **Built-in Packs**: folders here in `packs/`, compiled into the app. Current: `drupal`, `hello` (sample), `laravel` and `wordpress`. Each adds a one-click starter; the `wordpress` Pack also adds an Admin button with one-click login, site settings
  (core version, debug mode, maintenance mode), lists of plugins, themes and users, a tool to replace an address
  everywhere in the database, copying sites from the Local app, quick actions (update everything, clear caches, refresh permalinks), installing plugin or theme files from the Library,
  and licence keys for some commercial plugins. The `laravel` Pack also adds quick actions (migrations, caches,
  seeding) and a list of routes. The `drupal` Pack adds quick actions (clear caches, database updates).
- **Your own Packs**: `packs/<id>/pack.json` inside Portside's data folder (see Settings > Packs).

Packs are data only: Portside runs their steps itself and never loads code from a Pack into the app. Pack tools appear as lists and forms in the app; Packs never add their own screens or code.
