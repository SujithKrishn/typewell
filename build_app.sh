#!/bin/bash
# Builds "TypeWell Rust.app" (macOS). The 1.1 GB model is copied into the bundle so the app is self-contained.
set -e
cd "$(dirname "$0")"
MODEL="qwen2.5-1.5b-instruct-q4_k_m.gguf"
[ -f "models/$MODEL" ] || { echo "✗ models/$MODEL missing (download it from Hugging Face: Qwen/Qwen2.5-1.5B-Instruct-GGUF)"; exit 1; }

echo "▸ Compiling (release)…"
cargo build --release

APP="TypeWell Rust.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/typewell "$APP/Contents/MacOS/typewell"
cp Info.plist "$APP/Contents/Info.plist"
[ -f AppIcon.icns ] && cp AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cp "models/$MODEL" "$APP/Contents/Resources/$MODEL"

# Same stable local identity as the Swift app (created by ../TypeWell/setup_signing.sh), so the
# Accessibility permission survives rebuilds. Falls back to ad-hoc signing.
IDENTITY="TypeWell Local Signing"
if security find-identity -p codesigning 2>/dev/null | grep -q "$IDENTITY"; then
  codesign --force --deep --sign "$IDENTITY" "$APP"
  echo "▸ Signed with '$IDENTITY'"
else
  codesign --force --deep --sign - "$APP"
  echo "▸ Ad-hoc signed (permission will reset on every rebuild)"
fi
echo "▸ Built $APP"
