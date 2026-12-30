#!/usr/bin/env sh
set -eu

# Build and package MakerCraft for macOS (.app bundle inside tar.gz + SHA256SUMS.txt).
# Run from the repository root.

. ./packaging/env.sh

ARCH="${ARCH:-$(uname -m)}"
OUT_DIR="${OUT_DIR:-dist}"
STAGE="${OUT_DIR}/${BIN_NAME}-${VERSION}-macos-${ARCH}"
APP_BUNDLE="${STAGE}/${APP_NAME}.app"

cargo build --release --workspace

rm -rf "${STAGE}"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources" "${STAGE}/bin"

cp "target/release/${BIN_NAME}" "${APP_BUNDLE}/Contents/MacOS/${BIN_NAME}"
cp "target/release/${CLI_BIN}" "${STAGE}/bin/"
cp "target/release/${MCP_BIN}" "${STAGE}/bin/"
cp LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md README.md "${STAGE}/"

cat > "${APP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleDisplayName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleIdentifier</key>
    <string>${APP_ID}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleExecutable</key>
    <string>${BIN_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

ARCHIVE="${BIN_NAME}-${VERSION}-macos-${ARCH}.tar.gz"
tar -C "${OUT_DIR}" -czf "${OUT_DIR}/${ARCHIVE}" "${BIN_NAME}-${VERSION}-macos-${ARCH}"
(cd "${OUT_DIR}" && shasum -a 256 "${ARCHIVE}" > "${ARCHIVE}.sha256")

echo "Packaged ${OUT_DIR}/${ARCHIVE}"
