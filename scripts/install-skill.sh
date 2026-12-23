#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: install-skill.sh <project_dir> [--agent-dir <dir>]

Build a native gdcontext binary for the current OS and install the gdcontext
Agent Skill into <project_dir>/<agent_dir>/skills/gdcontext.

Options:
  --agent-dir <dir>   Target agent config directory name (default: auto-detect
                      existing .agents or .agent, falling back to .agents)
  -h, --help          Show this help message
EOF
}

if [[ $# -lt 1 ]]; then
  usage >&2
  exit 2
fi

PROJECT_DIR=""
AGENT_DIR=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --agent-dir)
      if [[ $# -lt 2 ]]; then
        echo "error: --agent-dir requires a value" >&2
        exit 2
      fi
      AGENT_DIR="$2"
      shift 2
      ;;
    -*)
      echo "error: unknown option '$1'" >&2
      usage >&2
      exit 2
      ;;
    *)
      if [[ -n "${PROJECT_DIR}" ]]; then
        echo "error: unexpected argument '$1'" >&2
        usage >&2
        exit 2
      fi
      PROJECT_DIR="$1"
      shift
      ;;
  esac
done

if [[ -z "${PROJECT_DIR}" ]]; then
  echo "error: <project_dir> is required" >&2
  usage >&2
  exit 2
fi

if [[ ! -d "${PROJECT_DIR}" ]]; then
  echo "error: project directory does not exist: ${PROJECT_DIR}" >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
PROJECT_DIR="$(cd "${PROJECT_DIR}" && pwd)"

if [[ -z "${AGENT_DIR}" ]]; then
  if [[ -d "${PROJECT_DIR}/.agents" ]]; then
    AGENT_DIR=".agents"
  elif [[ -d "${PROJECT_DIR}/.agent" ]]; then
    AGENT_DIR=".agent"
  else
    AGENT_DIR=".agents"
  fi
fi

OS_RAW="$(uname -s)"
ARCH_RAW="$(uname -m)"
BIN_NAME="gdcontext"
case "${OS_RAW}" in
  MINGW*|MSYS*|CYGWIN*)
    OS_LABEL="windows"
    BIN_NAME="gdcontext.exe"
    ;;
  Darwin)
    OS_LABEL="macos"
    ;;
  Linux)
    OS_LABEL="linux"
    ;;
  *)
    OS_LABEL="${OS_RAW}"
    ;;
esac

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found in PATH (install Rust toolchain from https://rustup.rs)" >&2
  exit 1
fi

echo "Building gdcontext for ${OS_LABEL}-${ARCH_RAW}..."
cargo build --release --offline --manifest-path "${ROOT_DIR}/Cargo.toml"

DEST_DIR="${PROJECT_DIR}/${AGENT_DIR}/skills/gdcontext"
rm -rf "${DEST_DIR}"
mkdir -p "${DEST_DIR}/scripts" "${DEST_DIR}/references"

cp "${ROOT_DIR}/skill/SKILL.md" "${DEST_DIR}/SKILL.md"
cp "${ROOT_DIR}/skill/references/cli-reference.md" "${DEST_DIR}/references/cli-reference.md"
install -m 755 "${ROOT_DIR}/target/release/${BIN_NAME}" "${DEST_DIR}/scripts/${BIN_NAME}"

VERSION="$("${DEST_DIR}/scripts/${BIN_NAME}" --version)"
echo "Installed ${VERSION} (${OS_LABEL}-${ARCH_RAW}) -> ${DEST_DIR}"
