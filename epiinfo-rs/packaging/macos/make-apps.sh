#!/bin/sh
# Build the macOS .app bundle: make-apps.sh <bin-dir> <out-dir> <version>
set -e
bin=$1; out=$2; version=$3
mkdir -p "$out"
name="Epi Info Sieben"
exe=epi-info
app="$out/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$(dirname "$0")/epi-info-sieben.icns" "$app/Contents/Resources/"
cp "$bin/$exe" "$app/Contents/MacOS/$exe"
for tool in epi-enter epi-analysis epi-dashboard epi-statcalc; do
  ln -sf "$exe" "$app/Contents/MacOS/$tool"
done
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.medical</string>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>org.epiinfo-rust.$exe</string>
  <key>CFBundleIconFile</key><string>epi-info-sieben</string>
  <key>CFBundleExecutable</key><string>$exe</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSAppNapIsDisabled</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>Epi Info Sieben uses the Wi-Fi to take a form from the base computer and to send it your records.</string>
</dict></plist>
PLIST
# Without a paid certificate, but over the whole app: the compiler signs only
# the program, and macOS keeps permissions by the signature. Only a Mac can.
if command -v codesign >/dev/null; then
  codesign --force --sign - "$app"
  codesign --verify --strict "$app"
fi
cp "$bin/epi" "$out/epi"
