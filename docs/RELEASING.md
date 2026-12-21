# Releasing Portside

Releases are built by GitHub Actions (`.github/workflows/release.yml`) and published as GitHub Releases.
Installed copies of Portside check `https://github.com/Moustachey/portside/releases/latest/download/latest.json`
and update themselves.

## One-time setup

1. **Create the updater signing key** (on your own computer, never commit it):

   ```bash
   npx tauri signer generate -w ~/.tauri/portside.key
   ```

   - Keep `~/.tauri/portside.key` and its password safe (e.g. in your password manager). If it's lost,
     existing installs can't verify future updates.
   - Copy the **public** key (`~/.tauri/portside.key.pub`) into `src-tauri/tauri.conf.json` →
     `plugins.updater.pubkey`, replacing `REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY`, and commit that change.

2. **Add repository secrets** (GitHub → Settings → Secrets and variables → Actions):
   - `TAURI_SIGNING_PRIVATE_KEY` — the contents of `~/.tauri/portside.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — its password

3. **macOS signing & notarisation** (needed before public release, so macOS doesn't block the app):
   Apple Developer Program membership, then add `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`,
   `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (app-specific password), `APPLE_TEAM_ID`.
   Until then, macOS builds are unsigned: right-click → Open the first time.

4. **Windows code signing** (recommended later) avoids SmartScreen warnings.

## Each release

1. Bump the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
2. Commit, then tag and push:

   ```bash
   git tag v0.1.0
   git push origin main --tags
   ```

   Use a hyphenated tag (e.g. `v0.2.0-beta.1`) for a pre-release.
3. Wait for the **Release** workflow to finish. It creates a **draft** release with installers and `latest.json`.
4. Check the draft, write release notes, then **Publish**. Apps update from the latest *published* release.

## Size budget

The workflow fails if a macOS/Windows installer or Linux .deb/.rpm exceeds 20 MB (`scripts/check-bundle-size.mjs`).
