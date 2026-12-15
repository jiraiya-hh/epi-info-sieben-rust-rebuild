#!/bin/sh
# Install Epi Info Sieben for this user: programs in ~/.local/bin, one
# "Epi Info Sieben" entry in the applications menu. No administrator rights needed.
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
apps="$HOME/.local/share/applications"
mkdir -p "$bin" "$apps"
for p in epi-info epi-enter epi-analysis epi-dashboard epi-statcalc epi; do
  install -m 755 "$here/$p" "$bin/$p"
done
# the full path, so the menu works even when ~/.local/bin is not on the PATH
# the icon (the little egret), in the sizes the desktop looks for
for s in 48 256 512; do
  d="$HOME/.local/share/icons/hicolor/${s}x${s}/apps"
  mkdir -p "$d"
  install -m 644 "$here/icons/epi-info-sieben-$s.png" "$d/epi-info-sieben.png"
done
sed "s|@BIN@|$bin|" "$here/epi-info.desktop" > "$apps/epi-info.desktop"
chmod 644 "$apps/epi-info.desktop"
# an old icon cache hides a new icon: refresh it, and the menu (never fatal)
gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 ||
  rm -f "$HOME/.local/share/icons/hicolor/icon-theme.cache"
update-desktop-database "$apps" >/dev/null 2>&1 || true
# version 0.1.0 had one menu entry per program; the start window replaces them
rm -f "$apps/epi-enter.desktop" "$apps/epi-analysis.desktop" "$apps/epi-dashboard.desktop" "$apps/epi-statcalc.desktop"
echo "Installed. Open \"Epi Info Sieben\" from your applications menu, or run $bin/epi-info."
echo "If the menu shows no egret icon yet, log out and back in."
