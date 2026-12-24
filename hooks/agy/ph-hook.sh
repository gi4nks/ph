#!/bin/sh
set -u
HOOK_INPUT=$(cat)
WORKDIR=$PWD

ph_debug_enabled() {
  case "${PH_DEBUG:-}" in
    1|true|TRUE|yes|YES|on|ON) return 0 ;;
    *) return 1 ;;
  esac
}

run_capture() {
  printf '%s' "$HOOK_INPUT" | ph hook agy --workdir "$WORKDIR" >/dev/null 2>"$1"
}

report_debug() {
  printf 'ph hook debug: tool=agy status=%s workdir=%s\n' "$1" "$WORKDIR" >&2
  if [ -s "$2" ]; then
    cat "$2" >&2
  fi
}

if ph_debug_enabled; then
  err_file=$(mktemp "${TMPDIR:-/tmp}/ph-hook-agy.XXXXXX" 2>/dev/null) || err_file=""
  if [ -n "$err_file" ]; then
    run_capture "$err_file"
    status=$?
    if [ "$status" -ne 0 ]; then
      report_debug "$status" "$err_file"
    fi
    rm -f "$err_file"
  else
    run_capture /dev/stderr
    status=$?
  fi
  printf '{"decision":"allow"}\n'
  exit "$status"
fi

(
  err_file=$(mktemp "${TMPDIR:-/tmp}/ph-hook-agy.XXXXXX" 2>/dev/null) || exit 0
  run_capture "$err_file"
  status=$?
  if [ "$status" -ne 0 ] && ph_debug_enabled; then
    report_debug "$status" "$err_file"
  fi
  rm -f "$err_file"
) </dev/null >/dev/null &
disown $! 2>/dev/null || true
printf '{"decision":"allow"}\n'
exit 0
