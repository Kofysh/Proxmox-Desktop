#!/usr/bin/env bash
set -euo pipefail
if [[ $# != 2 ]]; then
    echo "Usage: flatpak.sh LINUX_X64_BINARY OUTPUT_DIRECTORY" >&2
    exit 2
fi

installer=$(cd "$(dirname "$0")" && pwd)
app=io.github.Kofysh.ProxmoxDesktop
runtime=26.08
version=$(python3 -c 'import sys,tomllib; print(tomllib.load(open(sys.argv[1],"rb"))["package"]["version"])' "$installer/../app/Cargo.toml")
mkdir -p "$2"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
build="$stage/build"
install -Dm755 "$1" "$build/files/bin/proxmox-desktop"
install -Dm644 "$installer/../../LICENSE" "$build/files/share/licenses/$app/LICENSE"
install -m644 "$installer"/../app/fonts/*-OFL.txt "$build/files/share/licenses/$app/"
install -Dm644 "$installer/linux/$app.desktop" "$build/files/share/applications/$app.desktop"
install -Dm644 "$installer/linux/icons/hicolor/256x256/apps/$app.png" "$build/files/share/icons/hicolor/256x256/apps/$app.png"
cat > "$build/metadata" <<META
[Application]
name=$app
runtime=org.freedesktop.Platform/x86_64/$runtime
sdk=org.freedesktop.Sdk/x86_64/$runtime
META
flatpak build-finish --command=proxmox-desktop --share=network --share=ipc \
    --socket=wayland --socket=fallback-x11 --device=dri "$build"
flatpak build-export --arch=x86_64 "$stage/repo" "$build" stable
flatpak build-bundle --arch=x86_64 --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$stage/repo" "$2/proxmox-desktop-$version-linux-x64.flatpak" "$app" stable
