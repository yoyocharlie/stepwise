#!/usr/bin/env bash
set -euo pipefail

BIN_DIR="${STEPWISE_BIN_DIR:-$HOME/.local/bin}"
KEEP_DATA=0
PROJECT_UNINSTALL=0

usage() {
  cat <<'EOF'
Uninstall stepwise (binary, Claude Code skill, and state data)

Usage:
  uninstall.sh [options]

Options:
  --keep-data     Keep saved guides in ~/.local/state/stepwise
  --project       Also remove ./.claude/skills/stepwise in current directory
  --bin-dir DIR   Binary directory to check (default: ~/.local/bin)
  -h, --help      Show this help
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --keep-data) KEEP_DATA=1 ;;
    --project) PROJECT_UNINSTALL=1 ;;
    --bin-dir)
      shift
      [ "$#" -gt 0 ] || { echo "error: --bin-dir requires an argument" >&2; exit 1; }
      BIN_DIR="$1"
      ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown option: $1" >&2; usage; exit 1 ;;
  esac
  shift
done

removed=0

remove_file() {
  local p="$1"
  if [ -f "$p" ] || [ -L "$p" ]; then
    rm -f "$p"
    echo "Removed $p"
    removed=$((removed + 1))
  fi
}

remove_dir() {
  local p="$1"
  if [ -d "$p" ]; then
    rm -rf "$p"
    echo "Removed $p"
    removed=$((removed + 1))
  fi
}

remove_file "$BIN_DIR/stepwise"
remove_file "$HOME/.cargo/bin/stepwise"

remove_dir "$HOME/.claude/skills/stepwise"
remove_dir "$HOME/.agents/skills/stepwise"

if [ "$PROJECT_UNINSTALL" -eq 1 ]; then
  remove_dir "./.claude/skills/stepwise"
fi

if [ "$KEEP_DATA" -eq 0 ]; then
  STATE_DIR="${STEPWISE_DIR:-${XDG_STATE_HOME:-$HOME/.local/state}/stepwise}"
  remove_dir "$STATE_DIR"
fi

if [ "$removed" -eq 0 ]; then
  echo "stepwise is not installed."
else
  echo "Uninstalled stepwise cleanly."
fi
