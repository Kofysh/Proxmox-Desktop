#!/usr/bin/env bash
# Build reproducible x86-64 or ARM64 Linux packages of Proxmox Desktop:
#   proxmox-desktop_<version>-<release>_amd64.deb
#   proxmox-desktop-<version>-<release>.x86_64.rpm
#   proxmox-desktop-<version>-<release>-x86_64.pkg.tar.zst
#
# Usage: linux-packages.sh [--version V] [--release N] BINARY OUTPUT_DIR
#
# BINARY is the release build (e.g. target/release/proxmox-desktop); it is
# installed as /usr/bin/proxmox-desktop. The version defaults to app/Cargo.toml.
# Timestamps come from SOURCE_DATE_EPOCH, else the last git commit, so the
# same inputs give byte-identical packages.
#
# nFPM is taken from $NFPM when set, otherwise a pinned release is downloaded,
# checksum-verified and cached in target/packaging-tools. Nothing is installed
# system-wide and nothing is published.
set -euo pipefail

NFPM_VERSION=2.49.0
case "$(uname -m)" in
  x86_64)
    NFPM_ARCH=x86_64
    NFPM_SHA256=2afaa5ffb5e3493402e31e7c67a5a1fb42133e3f66fc315ca0051934125561c7 ;;
  aarch64)
    NFPM_ARCH=arm64
    NFPM_SHA256=d4eee71839e92c68cbd3b101640bad32d2856fc551acae0635be9118e48c9d9c ;;
  *) echo "Unsupported packaging host architecture" >&2; exit 1 ;;
esac

usage() { sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit "${1:-2}"; }

version="" release=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) version="${2:?}"; shift 2 ;;
    --release) release="${2:?}"; shift 2 ;;
    -h|--help) usage 0 ;;
    --) shift; break ;;
    -*) echo "Unknown option: $1" >&2; usage ;;
    *) break ;;
  esac
done
[[ $# -eq 2 ]] || usage
binary="$1" out="$2"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
desktop="$(dirname "$here")"
repo="$(dirname "$desktop")"
assets="$here/linux"

[[ -f "$binary" && -x "$binary" ]] || { echo "Binary not found or not executable: $binary" >&2; exit 1; }
case "$(file -b "$binary")" in
  *ELF\ 64-bit*x86-64*) deb_arch=amd64; pkg_arch=x86_64 ;;
  *ELF\ 64-bit*ARM\ aarch64*) deb_arch=arm64; pkg_arch=aarch64 ;;
  *) echo "Not a supported x86-64 or ARM64 ELF binary: $binary" >&2; exit 1 ;;
esac
[[ -f "$repo/LICENSE" ]] || { echo "Missing $repo/LICENSE" >&2; exit 1; }

if [[ -z "$version" ]]; then
  version="$(sed -n '/^\[package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p}' "$desktop/app/Cargo.toml" | head -n1)"
fi
[[ "$version" =~ ^[0-9][0-9A-Za-z.+~]*$ ]] || { echo "Invalid version: '$version'" >&2; exit 1; }
[[ "$release" =~ ^[1-9][0-9]*$ ]] || { echo "Invalid release: '$release'" >&2; exit 1; }

if [[ -z "${SOURCE_DATE_EPOCH:-}" ]]; then
  SOURCE_DATE_EPOCH="$(git -C "$repo" log -1 --format=%ct 2>/dev/null || echo 315532800)"
fi
export SOURCE_DATE_EPOCH

# --- pinned nFPM bootstrap ---------------------------------------------------
nfpm="${NFPM:-}"
if [[ -z "$nfpm" ]]; then
  tools="$desktop/target/packaging-tools/nfpm-$NFPM_VERSION-$NFPM_ARCH"
  nfpm="$tools/nfpm"
  if [[ ! -x "$nfpm" ]]; then
    mkdir -p "$tools"
    tarball="$tools/nfpm.tar.gz"
    curl -fsSL --retry 3 -o "$tarball" \
      "https://github.com/goreleaser/nfpm/releases/download/v$NFPM_VERSION/nfpm_${NFPM_VERSION}_Linux_$NFPM_ARCH.tar.gz"
    echo "$NFPM_SHA256  $tarball" | sha256sum -c --quiet -
    tar -xzf "$tarball" -C "$tools" nfpm
    rm -f "$tarball"
  fi
fi
"$nfpm" --version >/dev/null

# --- stage and package -------------------------------------------------------
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
install -m 0755 "$binary" "$stage/proxmox-desktop"
install -m 0644 "$desktop"/app/fonts/*-OFL.txt "$stage/"
strip --strip-unneeded "$stage/proxmox-desktop" 2>/dev/null || true

# nFPM expands environment variables only in some fields, so the template is
# rendered here instead.
mtime="$(date -u -d "@$SOURCE_DATE_EPOCH" +%Y-%m-%dT%H:%M:%SZ)"
sed -e "s|\${PD_ARCH}|$deb_arch|g" -e "s|\${PD_VERSION}|$version|g" -e "s|\${PD_RELEASE}|$release|g" \
    -e "s|\${PD_MTIME}|$mtime|g" -e "s|\${PD_STAGE}|$stage|g" \
    -e "s|\${PD_ASSETS}|$assets|g" -e "s|\${PD_LICENSE}|$repo/LICENSE|g" \
    "$assets/nfpm.yaml" > "$stage/nfpm.yaml"
if grep -v '^ *#' "$stage/nfpm.yaml" | grep -q '\${PD_'; then
  echo "Unrendered placeholder in nfpm.yaml" >&2; exit 1
fi

mkdir -p "$out"
out="$(cd "$out" && pwd)"
for packager in deb rpm archlinux; do
  "$nfpm" package --config "$stage/nfpm.yaml" --packager "$packager" --target "$out/"
done

cd "$out"
sha256sum proxmox-desktop_"$version"-"$release"_"$deb_arch".deb \
          proxmox-desktop-"$version"-"$release"."$pkg_arch".rpm \
          proxmox-desktop-"$version"-"$release"-"$pkg_arch".pkg.tar.zst | tee SHA256SUMS
