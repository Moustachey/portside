#!/bin/bash
# Portside cleanup for macOS.
#
# Removes Portside and everything it created: the app, its settings, logs,
# caches, the tools it downloaded, and the test sites it made in its DDEV
# sandbox. It does NOT touch your own DDEV setup (~/.ddev and your own
# projects), OrbStack or any other container engine, Docker images, or
# HTTPS certificates.
#
# Usage:
#   bash cleanup-macos.sh             # shows what it will do, then asks
#   bash cleanup-macos.sh --dry-run   # only shows what it would do
#   bash cleanup-macos.sh --yes       # no questions (keeps site folders)
#   bash cleanup-macos.sh --delete-site-folders   # also delete sandbox sites' files

set -u
ID="app.getportside.portside"
DRY=0; YES=0; DELETE_FOLDERS=0
for a in "$@"; do
  case "$a" in
    --dry-run) DRY=1 ;;
    --yes|-y) YES=1 ;;
    --delete-site-folders) DELETE_FOLDERS=1 ;;
    -h|--help) sed -n '2,17p' "$0"; exit 0 ;;
    *) echo "Unknown option: $a"; exit 2 ;;
  esac
done

say() { printf '%s\n' "$*"; }
run() { if [ "$DRY" = 1 ]; then local IFS=" "; say "  [dry run] $*"; else "$@"; fi; }
remove() { [ -e "$1" ] || return 0; say "  remove $1"; run rm -rf "$1"; }
confirm() {
  [ "$YES" = 1 ] && return 0
  [ "$DRY" = 1 ] && return 0
  read -r -p "$1 [y/N] " r; [[ "$r" =~ ^[Yy]$ ]]
}

SUPPORT="$HOME/Library/Application Support/$ID"
SANDBOX="$SUPPORT/ddev-sandbox"

say "Portside cleanup (macOS)"
say ""
confirm "Remove Portside and everything it created?" || { say "Nothing changed."; exit 0; }

say "1. Quitting Portside"
run osascript -e 'tell application "Portside" to quit' >/dev/null 2>&1
run pkill -x portside 2>/dev/null
run pkill -x Portside 2>/dev/null

say "2. Removing sites Portside created (in its sandbox)"
DDEV="$SUPPORT/bin/ddev"; [ -x "$DDEV" ] || DDEV="$(command -v ddev || true)"
if [ ! -d "$SANDBOX" ]; then
  say "  no sandbox found, skipping"
elif [ -z "$DDEV" ]; then
  say "  DDEV not found, skipping (the sandbox folder is still removed below)"
else
  # Safety: only continue if DDEV really uses the sandbox, never your ~/.ddev.
  REPORTED="$(DDEV_XDG_CONFIG_HOME="$SANDBOX" "$DDEV" version -j 2>/dev/null | grep -o '"global-ddev-dir":"[^"]*"' | cut -d'"' -f4)"
  case "$REPORTED" in
    "$SANDBOX/ddev"|"$SANDBOX/ddev/"|"~${SANDBOX#"$HOME"}/ddev")
      # Only sites Portside created itself are deleted. Sites you added from
      # your own folders are just forgotten (the sandbox folder is removed
      # below); their files and databases are never touched. Never use
      # `ddev list` here: it also shows every running site on the computer.
      CREATED="$SUPPORT/created-sites.json"
      NAMES="$( [ -f "$CREATED" ] && grep -o '"name": *"[^"]*"' "$CREATED" | sed 's/.*"\([^"]*\)"$/\1/' )"
      ROOTS="$( [ -f "$CREATED" ] && grep -o '"approot": *"[^"]*"' "$CREATED" | sed 's/.*"\([^"]*\)"$/\1/' )"
      if [ -z "$NAMES" ]; then say "  no sites created by Portside"; fi
      OLDIFS="$IFS"; IFS=$'\n'   # one entry per line, so paths may have spaces
      for n in $NAMES; do
        say "  ddev delete $n"
        run env DDEV_XDG_CONFIG_HOME="$SANDBOX" "$DDEV" delete --omit-snapshot --yes "$n"
      done
      if [ -n "$ROOTS" ]; then
        say "  site folders:"; printf '    %s\n' $ROOTS
        if [ "$DELETE_FOLDERS" = 1 ] || { [ "$YES" = 0 ] && confirm "  Delete these site folders too?"; }; then
          for r in $ROOTS; do
            case "$r" in ""|/|"$HOME"|"$HOME/") say "  skipped $r (too broad)" ;; *) remove "$r" ;; esac
          done
        else
          say "  kept site folders"
        fi
      fi
      IFS="$OLDIFS"
      ;;
    *)
      say "  DDEV isn't using the sandbox (needs DDEV 1.25.3+; reported: ${REPORTED:-unknown})."
      say "  Skipping site removal so your own DDEV projects are never touched."
      ;;
  esac
fi

# The built-in engine (experimental): stop and delete Portside's own Lima
# virtual machine. A Lima setup of your own (~/.lima) isn't touched.
LIMACTL="$SUPPORT/bin/lima/bin/limactl"
if [ -d "$HOME/.portside-lima" ]; then
  say "  stop and delete Portside's built-in engine (virtual machine in ~/.portside-lima)"
  if [ -x "$LIMACTL" ]; then
    run env LIMA_HOME="$HOME/.portside-lima" "$LIMACTL" delete --force portside >/dev/null 2>&1 || true
  fi
  remove "$HOME/.portside-lima"
fi

say "3. Removing the app"
remove "/Applications/Portside.app"
remove "$HOME/Applications/Portside.app"

say "4. Removing settings, data, logs and caches"
remove "$SUPPORT"
remove "$HOME/Library/Logs/$ID"
remove "$HOME/Library/Caches/$ID"
remove "$HOME/Library/WebKit/$ID"
remove "$HOME/Library/HTTPStorages/$ID"
remove "$HOME/Library/HTTPStorages/$ID.binarycookies"
remove "$HOME/Library/Preferences/$ID.plist"
remove "$HOME/Library/Saved Application State/$ID.savedState"

# Admin logins and licence keys Portside saved in the login keychain.
while security find-generic-password -s "$ID" >/dev/null 2>&1; do
  say "  remove an admin login from the keychain ($ID)"
  [ "$DRY" = 1 ] && break
  security delete-generic-password -s "$ID" >/dev/null 2>&1 || break
done

# The helper that adds site addresses without a password, and its sudoers rule.
if [ -e /usr/local/libexec/portside-hosts ] || [ -e /etc/sudoers.d/portside-hosts ]; then
  say "  remove Portside's site address helper (asks for your password):"
  say "    /usr/local/libexec/portside-hosts and /etc/sudoers.d/portside-hosts"
  run sudo rm -f /usr/local/libexec/portside-hosts /etc/sudoers.d/portside-hosts
fi

# Site addresses Portside added to the hosts file (lines ending "# added by Portside").
if grep -q "# added by Portside$" /etc/hosts 2>/dev/null; then
  say "  remove site addresses Portside added to /etc/hosts (asks for your password):"
  grep "# added by Portside$" /etc/hosts | sed 's/^/    /'
  run sudo sed -i '' '/# added by Portside$/d' /etc/hosts
fi

say ""
say "Done. Not touched: ~/.ddev and your own DDEV projects, OrbStack, Docker images, the HTTPS certificate authority (mkcert) in the System keychain."
say "Sites made with the sandbox switched off live in your normal DDEV list; remove those with: ddev delete <name>"
