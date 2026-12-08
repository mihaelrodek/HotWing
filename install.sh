#!/bin/sh
# HotWing installer for macOS and Linux.
# Run:  curl -fsSL https://raw.githubusercontent.com/mihaelrodek/HotWing/main/install.sh | sh
# Downloads the latest release, installs it for the current user (no sudo) and starts it.
# Run it again to update.
set -eu

base="https://github.com/mihaelrodek/HotWing/releases/latest/download"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

case "$(uname -s)" in
Darwin)
    case "$(uname -m)" in
    arm64) name=hotwing-macos-apple-silicon ;;
    *) name=hotwing-macos-intel ;;
    esac
    dir="${HOTWING_INSTALL_DIR:-$HOME/Applications}"
    echo "Downloading HotWing ($name)..."
    curl -fsSL -o "$tmp/hotwing.zip" "$base/$name.zip"
    unzip -q "$tmp/hotwing.zip" -d "$tmp/out"
    mkdir -p "$dir"
    rm -rf "$dir/HotWing.app"
    mv "$tmp/out/HotWing.app" "$dir/HotWing.app"
    chmod +x "$dir/HotWing.app/Contents/MacOS/hotwing"
    xattr -dr com.apple.quarantine "$dir/HotWing.app" 2>/dev/null || true
    echo "HotWing is installed in $dir/HotWing.app"
    [ -n "${HOTWING_NO_LAUNCH:-}" ] || open "$dir/HotWing.app"
    ;;
Linux)
    case "$(uname -m)" in
    aarch64 | arm64) name=hotwing-linux-arm64 ;;
    x86_64 | amd64) name=hotwing-linux-x64 ;;
    *) echo "No HotWing download for $(uname -m). Build it from source, see the README." >&2; exit 1 ;;
    esac
    dir="${HOTWING_INSTALL_DIR:-$HOME/.local/share/hotwing}"
    bin="$HOME/.local/bin"
    apps="$HOME/.local/share/applications"
    echo "Downloading HotWing ($name)..."
    curl -fsSL -o "$tmp/hotwing.tar.gz" "$base/$name.tar.gz"
    mkdir -p "$dir" "$bin" "$apps"
    tar -xzf "$tmp/hotwing.tar.gz" -C "$dir"
    chmod +x "$dir/hotwing"
    ln -sf "$dir/hotwing" "$bin/hotwing"
    sed "s|^Exec=hotwing|Exec=$dir/hotwing|" "$dir/hotwing.desktop" > "$apps/hotwing.desktop"
    echo "HotWing is installed in $dir"
    echo "Start it from the applications menu, or run: $bin/hotwing"
    [ -n "${HOTWING_NO_LAUNCH:-}" ] || (nohup "$dir/hotwing" >/dev/null 2>&1 &)
    ;;
*)
    echo "This installer is for macOS and Linux. On Windows, see the README." >&2
    exit 1
    ;;
esac
