#!/bin/bash
# Portside cleanup for Linux.
#
# Removes Portside and everything it created: the app, its settings, logs,
# caches, the tools it downloaded, and the test sites it made in its DDEV
# sandbox. It does NOT touch your own DDEV setup (~/.ddev and your own
# projects), Docker Engine, Docker images or HTTPS certificates. System
# changes Portside may have made (Docker Engine install, docker group) are
# listed at the end with the commands to undo them, but not undone.
#
# Usage:
#   bash cleanup-linux.sh             # shows what it will do, then asks
#   bash cleanup-linux.sh --dry-run   # only shows what it would do
#   bash cleanup-linux.sh --yes       # no questions (keeps site folders)
#   bash cleanup-linux.sh --delete-site-folders   # also delete sandbox sites' files

set -u
ID="app.getportside.portside"
DRY=0; YES=0; DELETE_FOLDERS=0
for a in "$@"; do
  case "$a" in
    --dry-run) DRY=1 ;;
    --yes|-y) YES=1 ;;
    --delete-site-folders) DELETE_FOLDERS=1 ;;
    -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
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

DATA="${XDG_DATA_HOME:-$HOME/.local/share}/$ID"
CONFIG="${XDG_CONFIG_HOME:-$HOME/.config}/$ID"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/$ID"
SANDBOX="$DATA/ddev-sandbox"

say "Portside cleanup (Linux)"
say ""
confirm "Remove Portside and everything it created?" || { say "Nothing changed."; exit 0; }

say "1. Quitting Portside"
run pkill -x portside 2>/dev/null

say "2. Removing sites Portside created (in its sandbox)"
DDEV="$DATA/bin/ddev"; [ -x "$DDEV" ] || DDEV="$(command -v ddev || true)"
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
      CREATED="$DATA/created-sites.json"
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

say "3. Removing the app"
if command -v dpkg >/dev/null 2>&1 && dpkg -s portside >/dev/null 2>&1; then
  say "  sudo apt-get remove -y portside (asks for your password)"
  run sudo apt-get remove -y portside
elif command -v rpm >/dev/null 2>&1 && rpm -q portside >/dev/null 2>&1; then
  say "  sudo dnf remove -y portside (asks for your password)"
  run sudo dnf remove -y portside
else
  say "  no installed package found (if you used the AppImage, delete that file yourself)"
fi

say "4. Removing settings, data, logs and caches"
remove "$DATA"
remove "$CONFIG"
remove "$CACHE"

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
  run sudo sed -i '/# added by Portside$/d' /etc/hosts
fi

say ""
say "Done. Not touched: ~/.ddev and your own DDEV projects, Docker Engine, Docker images, HTTPS certificates."
say ""
say "If Portside installed Docker Engine for you and you want it gone too (this removes ALL"
say "Docker containers and images on this computer), run these yourself:"
say "  sudo systemctl disable --now docker"
say "  sudo apt-get remove -y docker.io docker-buildx docker-compose-v2"
say "  sudo gpasswd -d \"$USER\" docker"
