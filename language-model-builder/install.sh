#!/usr/bin/env bash
# Build and install the Language Model Builder for the current user.
# Usage: ./install.sh [--install-deps] [--uninstall]
set -Eeuo pipefail

APP_NAME="language-model-builder"
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
APP_DATA="${DATA_HOME}/${APP_NAME}"
DESKTOP_DIR="${DATA_HOME}/applications"
INSTALL_DEPS=0
UNINSTALL=0
for arg in "$@"; do
  case "$arg" in
    --install-deps) INSTALL_DEPS=1 ;;
    --uninstall) UNINSTALL=1 ;;
    -h|--help) echo "Usage: $0 [--install-deps] [--uninstall]"; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; exit 2 ;;
  esac
done

if (( UNINSTALL )); then
  rm -f "${BIN_DIR}/${APP_NAME}" "${DESKTOP_DIR}/${APP_NAME}.desktop"
  echo "Removed executable and desktop entry. User data was preserved at ${APP_DATA}."
  exit 0
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust/Cargo not found. Install Rust stable with https://rustup.rs/ and rerun this script." >&2
  exit 1
fi
if (( INSTALL_DEPS )); then
  if [[ "$(uname -s)" == Linux* ]]; then
    if command -v apt-get >/dev/null 2>&1; then
      sudo apt-get update
      sudo apt-get install -y build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev libegl1-mesa-dev libgl1-mesa-dev libgtk-3-dev
    else
      echo "--install-deps currently supports apt-get only; install your distribution's X11/Wayland/GTK build dependencies manually." >&2
      exit 1
    fi
  elif [[ "$(uname -s)" == Darwin ]]; then
    xcode-select -p >/dev/null 2>&1 || xcode-select --install
  else
    echo "Unsupported operating system: $(uname -s)" >&2; exit 1
  fi
fi

mkdir -p "${BIN_DIR}" "${APP_DATA}" "${DESKTOP_DIR}"
echo "Building release binary (first build downloads Rust crates)..."
cd "${ROOT}"
cargo build --release
install -m 0755 "${ROOT}/target/release/${APP_NAME}" "${BIN_DIR}/${APP_NAME}"
install -m 0644 "${ROOT}/share/language-model-builder/knowledge_base.json" "${APP_DATA}/knowledge_base.json"
install -m 0644 "${ROOT}/share/language-model-builder/redis_cache_knowledge_base.json" "${APP_DATA}/redis_cache_knowledge_base.json"
install -m 0644 "${ROOT}/share/language-model-builder/workbench_knowledge.json" "${APP_DATA}/workbench_knowledge.json"
cat > "${DESKTOP_DIR}/${APP_NAME}.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Language Model Builder
Comment=Local-first educational language model builder
Exec=${BIN_DIR}/${APP_NAME}
Terminal=false
Categories=Education;Development;
EOF
chmod 0644 "${DESKTOP_DIR}/${APP_NAME}.desktop"
echo "Installed ${APP_NAME} to ${BIN_DIR}/${APP_NAME}"
case ":${PATH}:" in *":${BIN_DIR}:"*) ;; *) echo "Add ${BIN_DIR} to PATH, e.g. export PATH=\"\$HOME/.local/bin:\$PATH\"" ;; esac
echo "Knowledge base: ${APP_DATA}/knowledge_base.json"
echo "Redis cache curriculum: ${APP_DATA}/redis_cache_knowledge_base.json"
echo "Application data will be stored under ${APP_DATA}"
