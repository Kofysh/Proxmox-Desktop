#!/usr/bin/env bash
set -euo pipefail
if [[ $# != 2 ]]; then
    echo "Usage: flatpak.sh LINUX_BINARY OUTPUT_DIRECTORY" >&2
    exit 2
fi

case "$(file -b "$1")" in
    *ELF\ 64-bit*x86-64*) arch=x86_64; platform=x64 ;;
    *ELF\ 64-bit*ARM\ aarch64*) arch=aarch64; platform=arm64 ;;
    *) echo "Unsupported Linux binary architecture" >&2; exit 1 ;;
esac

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
install -Dm755 "$(command -v secret-tool)" "$build/files/bin/secret-tool"
for lib in libsecret-1.so.0 libgcrypt.so.20 libgpg-error.so.0; do
    path=$(ldd "$(command -v secret-tool)" | awk -v lib="$lib" '$1 == lib {print $3}')
    install -Dm644 "$path" "$build/files/lib/$lib"
done
for package in libsecret-tools libsecret-1-0 libgcrypt20 libgpg-error0; do
    install -Dm644 "/usr/share/doc/$package/copyright" "$build/files/share/licenses/$package/copyright"
done
cat > "$build/metadata" <<META
[Application]
name=$app
runtime=org.freedesktop.Platform/$arch/$runtime
sdk=org.freedesktop.Sdk/$arch/$runtime
META
flatpak build-finish --command=proxmox-desktop --share=network --share=ipc \
    --talk-name=org.freedesktop.secrets --socket=wayland --socket=fallback-x11 --device=dri "$build"
flatpak build-export --arch="$arch" "$stage/repo" "$build" stable
flatpak build-bundle --arch="$arch" --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$stage/repo" "$2/proxmox-desktop-$version-linux-$platform.flatpak" "$app" stable
test -x "$build/files/bin/secret-tool"
grep -q '^org.freedesktop.secrets=talk' "$build/metadata"
