#!/usr/bin/env bash
set -euo pipefail
export LIBGL_ALWAYS_SOFTWARE=1
export XDG_CONFIG_HOME="$(mktemp -d)"
pid=""
cleanup() {
    if [[ -n "$pid" ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi
    rm -rf "$XDG_CONFIG_HOME"
}
trap cleanup EXIT
mkdir -p target/screens
capture() {
    local name=$1
    shift
    local win="" log="$XDG_CONFIG_HOME/$name.log"
    target/debug/proxmox-desktop "$@" >"$log" 2>&1 &
    pid=$!
    for _ in {1..30}; do
        if ! kill -0 "$pid" 2>/dev/null; then cat "$log"; return 1; fi
        win=$(xdotool search --onlyvisible --pid "$pid" 2>/dev/null | sed -n '1p' || true)
        if [[ -z "$win" ]]; then
            win=$(xdotool search --onlyvisible --name '^Proxmox Desktop$' 2>/dev/null | sed -n '1p' || true)
        fi
        if [[ -n "$win" ]] && xdotool windowsize "$win" 1360 860; then break; fi
        win=""
        sleep 1
    done
    if [[ -z "$win" ]]; then
        echo "No visible application window for $name" >&2
        cat "$log"
        return 1
    fi
    xdotool mousemove 1510 925
    sleep 3
    import -window "$win" -depth 8 -strip "target/screens/$name.png"
    identify "target/screens/$name.png"
    kill "$pid" || true
    wait "$pid" || true
    pid=""
}
capture login
capture inventory --demo
capture settings --demo --settings
capture cluster --demo --cluster
capture hosts --demo --hosts
capture standalone --demo-standalone
mkdir -p "$XDG_CONFIG_HOME/ProxmoxDesktop"
printf '%s' '{"theme":0,"french":true}' > "$XDG_CONFIG_HOME/ProxmoxDesktop/profiles.json"
capture administration --demo --administration
capture wizard --demo --administration --create-vm
printf '%s' '{"theme":1,"french":true}' > "$XDG_CONFIG_HOME/ProxmoxDesktop/profiles.json"
capture light --demo
