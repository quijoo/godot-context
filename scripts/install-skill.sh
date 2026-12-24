#!/usr/bin/env bash
set -euo pipefail

DEFAULT_REPO="quijoo/godot-context"
DEFAULT_VERSION="latest"
DEFAULT_AGENT_DIR=".agents"

usage() {
  cat <<EOF
Usage: install-skill.sh <project_dir> [options]

Download a prebuilt gdcontext release bundle (binary + Agent Skill files) from
GitHub Releases and install it into <project_dir>/${DEFAULT_AGENT_DIR}/skills/gdcontext.

Options:
  --agent-dir <dir>   Target agent directory name (default: ${DEFAULT_AGENT_DIR})
  --version <tag>     Release tag to download (default: ${DEFAULT_VERSION}, e.g. v0.4.0)
  --repo <owner/repo> GitHub repository (default: ${DEFAULT_REPO})
  --from-source       Build from local source with cargo instead of downloading
  -h, --help          Show this help message
EOF
}

if [[ $# -lt 1 ]]; then
  usage >&2
  exit 2
fi

PROJECT_DIR=""
AGENT_DIR="${DEFAULT_AGENT_DIR}"
VERSION="${DEFAULT_VERSION}"
REPO="${DEFAULT_REPO}"
FROM_SOURCE=0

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
    --version)
      if [[ $# -lt 2 ]]; then
        echo "error: --version requires a value" >&2
        exit 2
      fi
      VERSION="$2"
      shift 2
      ;;
    --repo)
      if [[ $# -lt 2 ]]; then
        echo "error: --repo requires a value" >&2
        exit 2
      fi
      REPO="$2"
      shift 2
      ;;
    --from-source)
      FROM_SOURCE=1
      shift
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

PROJECT_DIR="$(cd "${PROJECT_DIR}" && pwd)"
DEST_DIR="${PROJECT_DIR}/${AGENT_DIR}/skills/gdcontext"

OS_RAW="$(uname -s)"
ARCH_RAW="$(uname -m)"
BIN_NAME="gdcontext"
ARCHIVE_EXT="tar.gz"
PLATFORM=""

case "${OS_RAW}" in
  Linux)
    case "${ARCH_RAW}" in
      x86_64|amd64) PLATFORM="linux-x86_64" ;;
    esac
    ;;
  Darwin)
    case "${ARCH_RAW}" in
      arm64|aarch64) PLATFORM="macos-arm64" ;;
    esac
    ;;
  MINGW*|MSYS*|CYGWIN*)
    BIN_NAME="gdcontext.exe"
    ARCHIVE_EXT="zip"
    case "${ARCH_RAW}" in
      x86_64|amd64) PLATFORM="windows-x86_64" ;;
    esac
    ;;
esac

if [[ "${FROM_SOURCE}" -eq 1 ]]; then
  SCRIPT_PATH="${BASH_SOURCE[0]:-}"
  if [[ -z "${SCRIPT_PATH}" || ! -f "${SCRIPT_PATH}" ]]; then
    echo "error: --from-source must be run from a local checkout of gdcontext" >&2
    exit 1
  fi
  SCRIPT_DIR="$(cd "$(dirname "${SCRIPT_PATH}")" && pwd)"
  ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

  if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo not found in PATH (install Rust toolchain from https://rustup.rs)" >&2
    exit 1
  fi

  echo "Building gdcontext from source (${OS_RAW}-${ARCH_RAW})..."
  cargo build --release --offline --manifest-path "${ROOT_DIR}/Cargo.toml"

  rm -rf "${DEST_DIR}"
  mkdir -p "${DEST_DIR}/scripts" "${DEST_DIR}/references"
  cp "${ROOT_DIR}/skill/SKILL.md" "${DEST_DIR}/SKILL.md"
  cp "${ROOT_DIR}/skill/references/cli-reference.md" "${DEST_DIR}/references/cli-reference.md"
  install -m 755 "${ROOT_DIR}/target/release/${BIN_NAME}" "${DEST_DIR}/scripts/${BIN_NAME}"

  INSTALLED_VERSION="$("${DEST_DIR}/scripts/${BIN_NAME}" --version)"
  echo "Installed ${INSTALLED_VERSION} (source) -> ${DEST_DIR}"
  exit 0
fi

if [[ -z "${PLATFORM}" ]]; then
  echo "error: unsupported prebuilt platform: ${OS_RAW} ${ARCH_RAW}" >&2
  echo "Supported prebuilt platforms: linux-x86_64, macos-arm64, windows-x86_64." >&2
  echo "Tip: clone the repository and pass --from-source to build locally with cargo." >&2
  exit 1
fi

ASSET_NAME="gdcontext-${PLATFORM}.${ARCHIVE_EXT}"
DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${VERSION}/${ASSET_NAME}"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

ARCHIVE_PATH="${TMP_DIR}/${ASSET_NAME}"
echo "Downloading ${ASSET_NAME} (${VERSION}) from ${REPO}..."

if command -v curl >/dev/null 2>&1; then
  curl -fsSL -o "${ARCHIVE_PATH}" "${DOWNLOAD_URL}"
elif command -v wget >/dev/null 2>&1; then
  wget -qO "${ARCHIVE_PATH}" "${DOWNLOAD_URL}"
else
  echo "error: curl or wget is required to download release assets" >&2
  exit 1
fi

EXTRACT_DIR="${TMP_DIR}/extract"
mkdir -p "${EXTRACT_DIR}"

if [[ "${ARCHIVE_EXT}" == "tar.gz" ]]; then
  tar -xzf "${ARCHIVE_PATH}" -C "${EXTRACT_DIR}"
else
  if command -v unzip >/dev/null 2>&1; then
    unzip -q "${ARCHIVE_PATH}" -d "${EXTRACT_DIR}"
  else
    echo "error: unzip is required to extract ${ASSET_NAME}" >&2
    exit 1
  fi
fi

BUNDLE_DIR="${EXTRACT_DIR}/gdcontext"
if [[ ! -f "${BUNDLE_DIR}/SKILL.md" || ! -f "${BUNDLE_DIR}/scripts/${BIN_NAME}" ]]; then
  echo "error: downloaded archive is missing expected skill files" >&2
  exit 1
fi

rm -rf "${DEST_DIR}"
mkdir -p "${DEST_DIR}/scripts" "${DEST_DIR}/references"
cp "${BUNDLE_DIR}/SKILL.md" "${DEST_DIR}/SKILL.md"
cp -R "${BUNDLE_DIR}/references/." "${DEST_DIR}/references/"
install -m 755 "${BUNDLE_DIR}/scripts/${BIN_NAME}" "${DEST_DIR}/scripts/${BIN_NAME}"

INSTALLED_VERSION="$("${DEST_DIR}/scripts/${BIN_NAME}" --version)"
echo "Installed ${INSTALLED_VERSION} (${PLATFORM}) -> ${DEST_DIR}"
