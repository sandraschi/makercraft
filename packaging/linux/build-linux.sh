#!/usr/bin/env sh
set -eu

# Build and package MakerCraft for Linux (tar.gz bundle + SHA256SUMS.txt).
# Run from the repository root.

. ./packaging/env.sh

ARCH="${ARCH:-$(uname -m)}"
OUT_DIR="${OUT_DIR:-dist}"
STAGE="${OUT_DIR}/${BIN_NAME}-${VERSION}-linux-${ARCH}"

cargo build --release --workspace

rm -rf "${STAGE}"
mkdir -p "${STAGE}/bin" "${STAGE}/share/applications"

cp "target/release/${BIN_NAME}" "${STAGE}/bin/"
cp "target/release/${CLI_BIN}" "${STAGE}/bin/"
cp "target/release/${MCP_BIN}" "${STAGE}/bin/"
cp "packaging/linux/makercraft.desktop" "${STAGE}/share/applications/"
cp LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md README.md "${STAGE}/"

ARCHIVE="${BIN_NAME}-${VERSION}-linux-${ARCH}.tar.gz"
tar -C "${OUT_DIR}" -czf "${OUT_DIR}/${ARCHIVE}" "${BIN_NAME}-${VERSION}-linux-${ARCH}"
(cd "${OUT_DIR}" && sha256sum "${ARCHIVE}" > "${ARCHIVE}.sha256")

echo "Packaged ${OUT_DIR}/${ARCHIVE}"
