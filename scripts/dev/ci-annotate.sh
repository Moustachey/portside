#!/usr/bin/env bash
# Turns the important lines of a failed CI step's log into GitHub annotations,
# which show on the run's page without signing in.
# Usage: ci-annotate.sh <title> <log file>
title="$1"
log="$2"
lines=$(sed 's/\x1b\[[0-9;]*m//g' "$log" \
  | grep -E -A3 "^---- |panicked at|left:|right:|^error|^warning: unused|didn't exit successfully|signal:|FAILED" \
  | head -60)
# Nothing recognised: show the end of the log instead.
[ -z "$lines" ] && lines=$(sed 's/\x1b\[[0-9;]*m//g' "$log" | tail -30)
# One annotation, with %0A for new lines (GitHub's escape for them).
body=$(printf '%s' "$lines" | sed 's/%/%25/g' | awk 'BEGIN{ORS="%0A"} {print}')
echo "::error title=${title}::${body}"
