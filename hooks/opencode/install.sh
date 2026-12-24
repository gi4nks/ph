#!/usr/bin/env bash
# install.sh — Install the ph OpenCode capture shim
#
# Copies the bundled ph-plugin.ts shim directly (or fetches it from upstream if
# the local shim is absent); no npm, tsc, or separate Node/TS install is needed.
# OpenCode loads the shim with its own plugin runtime, and the shim delegates
# capture to the pure-Rust `ph hook opencode` command.
#
# Usage: ./install.sh [--global|--project]
#   --global   Install in ~/.config/opencode/plugins/ (default)
#   --project  Install in .opencode/plugins/ (current directory)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PLUGIN_SOURCE="$SCRIPT_DIR/ph-plugin.ts"
PLUGIN_URL="https://raw.githubusercontent.com/gi4nks/ph/main/hooks/opencode/ph-plugin.ts"
MODE="${1:---global}"

case "$MODE" in
  --global)
    TARGET_DIR="$HOME/.config/opencode/plugins"
    ;;
  --project)
    TARGET_DIR=".opencode/plugins"
    mkdir -p "$TARGET_DIR"
    TARGET_DIR="$(cd "$TARGET_DIR" && pwd)"
    ;;
  *)
    echo "Usage: $0 [--global|--project]"
    exit 1
    ;;
esac

mkdir -p "$TARGET_DIR"

TARGET_FILE="$TARGET_DIR/ph-plugin.ts"

if [ -f "$TARGET_FILE" ]; then
  echo "Updating existing plugin at $TARGET_FILE"
else
  echo "Installing plugin to $TARGET_FILE"
fi

TMP_FILE="$(mktemp)"
trap 'rm -f "$TMP_FILE"' EXIT
if [ -f "$PLUGIN_SOURCE" ]; then
  cp "$PLUGIN_SOURCE" "$TMP_FILE"
elif command -v curl >/dev/null 2>&1; then
  curl -fsSL "$PLUGIN_URL" -o "$TMP_FILE"
else
  echo "Error: bundled shim $PLUGIN_SOURCE is missing and curl is unavailable; cannot fetch $PLUGIN_URL" >&2
  exit 1
fi
chmod 0644 "$TMP_FILE"
mv "$TMP_FILE" "$TARGET_FILE"
trap - EXIT

echo "✅ ph OpenCode capture shim installed at $TARGET_FILE"

if ! command -v ph >/dev/null 2>&1; then
  echo "⚠️  'ph' is not on PATH; capture requires the ph binary (\`ph hook opencode\`)." >&2
fi

echo ""
echo "The shim is loaded automatically on next OpenCode startup and calls"
echo "\`ph hook opencode\` with {tool, prompt, response, workdir, metadata} on stdin."
echo "Set PH_DEBUG=1 to surface hook errors on stderr."
echo "To verify: opencode config will show the plugin in the plugin list."
echo ""
echo "To uninstall: rm $TARGET_FILE"
