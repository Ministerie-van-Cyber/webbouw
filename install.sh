#!/usr/bin/env bash
# Webbouw installer for macOS and Linux.
# Run it from the unzipped (or cloned) folder:  ./install.sh
#   --no-launcher  don't create the app launcher (Applications folder / app menu)
#   --uninstall    remove Webbouw, its launcher and its settings
#   -y             answer yes to every question
set -euo pipefail

cd "$(dirname "$0")"
YES=0
LAUNCHER=1
UNINSTALL=0
for a in "$@"; do
  case "$a" in
    -y|--yes) YES=1 ;;
    --no-launcher) LAUNCHER=0 ;;
    --uninstall) UNINSTALL=1 ;;
    -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
    *) echo "unknown option: $a"; exit 2 ;;
  esac
done

bold() { printf '\033[1m%s\033[0m\n' "$*"; }
ask() { # ask "question" -> 0 for yes
  [ "$YES" = 1 ] && return 0
  read -r -p "$1 [Y/n] " r </dev/tty || r=n
  [ -z "$r" ] || [ "$r" = y ] || [ "$r" = Y ] || [ "$r" = j ] || [ "$r" = J ]
}
have() { command -v "$1" >/dev/null 2>&1; }

OS=$(uname -s)
APP="$HOME/Applications/Webbouw.app"
DESKTOP="$HOME/.local/share/applications/webbouw.desktop"
ICON="$HOME/.local/share/icons/hicolor/512x512/apps/webbouw.png"

if [ "$UNINSTALL" = 1 ]; then
  bold "Removing Webbouw"
  [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
  have cargo && cargo uninstall webbouw 2>/dev/null || true
  rm -rf "$APP"
  rm -f "$DESKTOP" "$ICON"
  if ask "Also remove settings (recent files, theme)?"; then
    rm -rf "$HOME/Library/Application Support/Webbouw" "$HOME/Library/Application Support/webbouw" "$HOME/.local/share/webbouw"
  fi
  echo "Done. Your pages and projects are untouched."
  exit 0
fi

bold "Webbouw installer ($OS)"

# --- system packages ---------------------------------------------------------
if [ "$OS" = Darwin ]; then
  if ! xcode-select -p >/dev/null 2>&1; then
    bold "The Xcode command line tools (compiler/linker) are missing."
    if ask "Install them now (a macOS dialog will open)?"; then
      xcode-select --install || true
      echo "Finish the Xcode installer, then run ./install.sh again."
      exit 1
    fi
  fi
elif [ "$OS" = Linux ]; then
  if have apt-get; then
    pkgs=()
    need() { dpkg -s "$1" >/dev/null 2>&1 || pkgs+=("$1"); }
    need build-essential; need libxkbcommon-x11-0; need libgl1; need xdg-desktop-portal
    if [ ${#pkgs[@]} -gt 0 ] && ask "Install with apt (needs sudo): ${pkgs[*]}?"; then
      sudo apt-get update && sudo apt-get install -y "${pkgs[@]}"
    fi
  elif have dnf; then
    p="gcc libxkbcommon-x11 mesa-libGL xdg-desktop-portal"
    if ask "Install with dnf (needs sudo): $p?"; then sudo dnf install -y $p || true; fi
  elif have pacman; then
    p="base-devel libxkbcommon-x11 mesa xdg-desktop-portal"
    if ask "Install with pacman (needs sudo): $p?"; then sudo pacman -S --needed --noconfirm $p || true; fi
  else
    echo "Unknown package manager: make sure a C compiler, libxkbcommon-x11 and OpenGL are installed."
  fi
else
  echo "Unsupported OS: $OS. On Windows, use install.ps1 instead."; exit 1
fi

# --- Rust ----------------------------------------------------------------------
if ! have cargo; then
  [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
fi
if ! have cargo; then
  bold "Rust is not installed."
  if ask "Install Rust with rustup (https://rustup.rs)?"; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    . "$HOME/.cargo/env"
  else
    echo "Webbouw needs Rust to build. Aborting."; exit 1
  fi
else
  rustup update stable >/dev/null 2>&1 || true
fi

# --- build & install ------------------------------------------------------------
bold "Building Webbouw (the first build takes a few minutes)…"
cargo install --path crates/webbouw --locked --force
# Webbouw used to be called WebCraft: remove the old program and launcher (settings move over
# automatically on the first start).
cargo uninstall webcraft >/dev/null 2>&1 || true
rm -rf "$HOME/Applications/WebCraft.app"
rm -f "$HOME/.local/share/applications/webcraft.desktop" "$HOME/.local/share/icons/hicolor/512x512/apps/webcraft.png"
BIN="$HOME/.cargo/bin/webbouw"
bold "Installed: $BIN"

# --- app launcher: start Webbouw like any other program ----------------------------
if [ "$LAUNCHER" = 1 ]; then
  tmp=$(mktemp -d)
  "$BIN" --write-icon "$tmp/icon.png" || true
  version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
  if [ "$OS" = Darwin ]; then
    rm -rf "$APP"
    mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
    cp "$BIN" "$APP/Contents/MacOS/webbouw"
    cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Webbouw</string>
  <key>CFBundleDisplayName</key><string>Webbouw</string>
  <key>CFBundleIdentifier</key><string>local.webbouw</string>
  <key>CFBundleExecutable</key><string>webbouw</string>
  <key>CFBundleIconFile</key><string>webbouw</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
    if [ -f "$tmp/icon.png" ] && have sips && have iconutil; then
      mkdir -p "$tmp/webbouw.iconset"
      for s in 16 32 128 256 512; do
        sips -z $s $s "$tmp/icon.png" --out "$tmp/webbouw.iconset/icon_${s}x${s}.png" >/dev/null
        d=$((s * 2)); [ $d -le 512 ] && sips -z $d $d "$tmp/icon.png" --out "$tmp/webbouw.iconset/icon_${s}x${s}@2x.png" >/dev/null
      done
      cp "$tmp/icon.png" "$tmp/webbouw.iconset/icon_512x512@2x.png"
      iconutil -c icns "$tmp/webbouw.iconset" -o "$APP/Contents/Resources/webbouw.icns" || true
    fi
    codesign --force --deep -s - "$APP" >/dev/null 2>&1 || true
    touch "$APP"
    bold "App: $APP (find it with Spotlight or Launchpad; drag it to the Dock to keep it)"
  else
    mkdir -p "$(dirname "$ICON")" "$(dirname "$DESKTOP")"
    [ -f "$tmp/icon.png" ] && cp "$tmp/icon.png" "$ICON"
    cat > "$DESKTOP" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Webbouw
GenericName=Web Page Editor
Comment=Visual HTML & CSS editor
Exec=$BIN %F
Icon=webbouw
Terminal=false
Categories=Development;WebDevelopment;
MimeType=text/html;
Keywords=html;css;web;website;editor;
StartupWMClass=webbouw
DESKTOP
    have update-desktop-database && update-desktop-database "$(dirname "$DESKTOP")" >/dev/null 2>&1 || true
    have gtk-update-icon-cache && gtk-update-icon-cache -q "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
    bold "Launcher: Webbouw is now in your app menu"
  fi
  rm -rf "$tmp"
fi

echo
bold "Done!"
if [ "$LAUNCHER" = 1 ]; then
  echo "Start Webbouw from your apps: it opens with a start screen (new page, new project, open, recent)."
fi
echo "From a terminal:  webbouw   (or: webbouw page.html, webbouw my-site/)"
case ":$PATH:" in *":$HOME/.cargo/bin:"*) ;; *) echo "(open a new terminal first, or add ~/.cargo/bin to your PATH)";; esac
