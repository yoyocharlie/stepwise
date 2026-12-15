#!/usr/bin/env bash
set -euo pipefail

REPO="${STEPWISE_REPO:-yoyocharlie/stepwise}"
BRANCH="${STEPWISE_BRANCH:-main}"
BIN_DIR="${STEPWISE_BIN_DIR:-$HOME/.local/bin}"
PROJECT_INSTALL=0
ALL_AGENTS=0
FROM_SOURCE=0
UNINSTALL=0

usage() {
  cat <<'EOF'
Install stepwise (Rust TUI binary + Claude Code skill)

Usage:
  install.sh [options]

Options:
  --project       Install skill into ./.claude/skills/stepwise (instead of ~/.claude/skills/stepwise)
  --all-agents    Also install skill into ~/.agents/skills/stepwise
  --from-source   Build binary from source using cargo instead of downloading prebuilt binary
  --bin-dir DIR   Install binary to DIR (default: ~/.local/bin)
  --repo OWNER/R  GitHub repo (default: yoyocharlie/stepwise)
  --uninstall     Uninstall stepwise binary, skill, and state data
  -h, --help      Show this help
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --project) PROJECT_INSTALL=1 ;;
    --all-agents) ALL_AGENTS=1 ;;
    --from-source) FROM_SOURCE=1 ;;
    --bin-dir)
      shift
      [ "$#" -gt 0 ] || { echo "error: --bin-dir requires an argument" >&2; exit 1; }
      BIN_DIR="$1"
      ;;
    --repo)
      shift
      [ "$#" -gt 0 ] || { echo "error: --repo requires an argument" >&2; exit 1; }
      REPO="$1"
      ;;
    --uninstall) UNINSTALL=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown option: $1" >&2; usage; exit 1 ;;
  esac
  shift
done

if [ "$UNINSTALL" -eq 1 ]; then
  args=()
  [ "$PROJECT_INSTALL" -eq 1 ] && args+=(--project)
  args+=(--bin-dir "$BIN_DIR")
  if [ -n "${STEPWISE_LOCAL_SOURCE:-}" ] && [ -f "$STEPWISE_LOCAL_SOURCE/uninstall.sh" ]; then
    exec bash "$STEPWISE_LOCAL_SOURCE/uninstall.sh" "${args[@]}"
  fi
  UNINSTALL_URL="https://raw.githubusercontent.com/$REPO/$BRANCH/uninstall.sh"
  curl -fsSL "$UNINSTALL_URL" | bash -s -- "${args[@]}"
  exit 0
fi

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

detect_target() {
  local raw_os raw_arch os arch
  raw_os="$(uname -s)"
  raw_arch="$(uname -m)"

  case "$raw_os" in
    Darwin) os="darwin" ;;
    Linux)  os="linux" ;;
    *)      return 1 ;;
  esac

  case "$raw_arch" in
    arm64|aarch64) arch="arm64" ;;
    x86_64|amd64)  arch="x86_64" ;;
    *)             return 1 ;;
  esac

  echo "${os}-${arch}"
}

install_binary_from_release() {
  local target="$1"
  local url="https://github.com/$REPO/releases/latest/download/stepwise-${target}.tar.gz"
  local archive="$TMP_DIR/stepwise.tar.gz"

  echo "Downloading prebuilt binary ($target)..."
  if ! curl -fsSL "$url" -o "$archive"; then
    return 1
  fi
  tar -xzf "$archive" -C "$TMP_DIR"
  local found=""
  if [ -f "$TMP_DIR/stepwise" ]; then
    found="$TMP_DIR/stepwise"
  else
    found="$(find "$TMP_DIR" -maxdepth 2 -type f -name stepwise | head -n 1 || true)"
  fi
  if [ -z "$found" ]; then
    return 1
  fi
  mkdir -p "$BIN_DIR"
  install -m 755 "$found" "$BIN_DIR/stepwise"
  return 0
}

install_binary_from_source() {
  if ! command -v cargo >/dev/null 2>&1; then
    echo "error: prebuilt binary unavailable and 'cargo' is not installed." >&2
    echo "Install Rust via https://rustup.rs and re-run this installer." >&2
    exit 1
  fi

  local src_dir
  if [ -n "${STEPWISE_LOCAL_SOURCE:-}" ] && [ -f "$STEPWISE_LOCAL_SOURCE/Cargo.toml" ]; then
    src_dir="$STEPWISE_LOCAL_SOURCE"
    echo "Building stepwise from local source ($src_dir)..."
  else
    if ! command -v git >/dev/null 2>&1; then
      echo "error: 'git' is required to build from source." >&2
      exit 1
    fi
    src_dir="$TMP_DIR/src"
    echo "Cloning $REPO and building from source..."
    git clone --depth 1 --branch "$BRANCH" "https://github.com/$REPO.git" "$src_dir"
  fi

  cargo build --release --locked --manifest-path "$src_dir/Cargo.toml"
  mkdir -p "$BIN_DIR"
  install -m 755 "$src_dir/target/release/stepwise" "$BIN_DIR/stepwise"
}

install_skill_files() {
  local dest="$1"
  mkdir -p "$dest/references"

  if [ -n "${STEPWISE_LOCAL_SOURCE:-}" ] && [ -f "$STEPWISE_LOCAL_SOURCE/skills/stepwise/SKILL.md" ]; then
    cp "$STEPWISE_LOCAL_SOURCE/skills/stepwise/SKILL.md" "$dest/SKILL.md"
    cp "$STEPWISE_LOCAL_SOURCE/skills/stepwise/references/schema.md" "$dest/references/schema.md"
  else
    local base_raw="https://raw.githubusercontent.com/$REPO/$BRANCH/skills/stepwise"
    curl -fsSL "$base_raw/SKILL.md" -o "$dest/SKILL.md"
    curl -fsSL "$base_raw/references/schema.md" -o "$dest/references/schema.md"
  fi
  echo "Installed skill → $dest"
}

# 1. Install binary
installed_bin=0
if [ "$FROM_SOURCE" -eq 0 ] && [ -z "${STEPWISE_LOCAL_SOURCE:-}" ]; then
  if target="$(detect_target)"; then
    if install_binary_from_release "$target"; then
      installed_bin=1
    else
      echo "Prebuilt release binary not available yet for $target; falling back to cargo build..."
    fi
  fi
fi

if [ "$installed_bin" -eq 0 ]; then
  install_binary_from_source
fi
echo "Installed binary → $BIN_DIR/stepwise"

# 2. Install skill
if [ "$PROJECT_INSTALL" -eq 1 ]; then
  install_skill_files "./.claude/skills/stepwise"
else
  install_skill_files "$HOME/.claude/skills/stepwise"
fi

if [ "$ALL_AGENTS" -eq 1 ]; then
  install_skill_files "$HOME/.agents/skills/stepwise"
fi

# 3. Verify PATH
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *)
    echo ""
    echo "Note: $BIN_DIR is not on your PATH. Add it with:"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
    ;;
esac

echo ""
echo "Done! Try the interactive TUI with:"
echo "  stepwise demo && stepwise"
echo "In Claude Code, invoke /stepwise or ask for step-by-step setup instructions."
