#!/usr/bin/env bash
set -euo pipefail
export LIBGL_ALWAYS_SOFTWARE=1
export XDG_CONFIG_HOME="$(mktemp -d)"
trap 'rm -rf "$XDG_CONFIG_HOME"' EXIT
mkdir -p target/screens
capture() {
    local name=$1
    shift
    target/debug/proxmox-desktop "$@" &
    local pid=$!
    local win
    sleep 4
    win=$(xwininfo -root -tree | awk '/0x[0-9a-f]+ .* [0-9][0-9][0-9]+x[0-9][0-9][0-9]+[+]/ {print $1; exit}')
    test -n "$win"
    xdotool windowsize "$win" 1360 860
    xdotool mousemove 1510 925
    sleep 3
    import -window "$win" -depth 8 -strip "target/screens/$name.png"
    identify "target/screens/$name.png"
    kill "$pid" || true
    wait "$pid" || true
}
capture login
capture inventory --demo
capture cluster --demo --cluster
capture hosts --demo --hosts
capture standalone --demo-standalone
mkdir -p "$XDG_CONFIG_HOME/ProxmoxDesktop"
printf '%s' '{"theme":0,"french":true}' > "$XDG_CONFIG_HOME/ProxmoxDesktop/profiles.json"
capture administration --demo --administration
capture wizard --demo --administration --create-vm
printf '%s' '{"theme":1,"french":true}' > "$XDG_CONFIG_HOME/ProxmoxDesktop/profiles.json"
capture light --demo
