#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
OUT_DIR="${1:-${ROOT_DIR}/dist/gdcontext}"

cargo build --release --manifest-path "${ROOT_DIR}/Cargo.toml"

rm -rf "${OUT_DIR}"
mkdir -p "${OUT_DIR}/scripts" "${OUT_DIR}/references"

cp "${ROOT_DIR}/skill/SKILL.md" "${OUT_DIR}/SKILL.md"
cp "${ROOT_DIR}/skill/references/cli-reference.md" "${OUT_DIR}/references/cli-reference.md"
install -m 755 "${ROOT_DIR}/target/release/gdcontext" "${OUT_DIR}/scripts/gdcontext"

"${OUT_DIR}/scripts/gdcontext" --version >/dev/null
echo "Packaged Agent Skill at: ${OUT_DIR}"
