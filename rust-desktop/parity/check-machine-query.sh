#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C.UTF-8

parity_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
repo_root=$(cd -- "$parity_dir/../.." && pwd -P)
port_file="$parity_dir/machine-query-port.rs"
inputs_file="$parity_dir/machine-query-inputs.jsonl"

for file in "$port_file" "$inputs_file"; do
    if [[ ! -r "$file" ]]; then
        printf 'Missing or unreadable parity fixture: %s\n' "$file" >&2
        exit 1
    fi
done

scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT

baseline="$scratch/baseline"
crate="$scratch/machine-query"
mkdir -- "$baseline"
cp -- "$repo_root/Proxmox Desktop/Services/MachineQuery.cs" "$baseline/"
cp -- "$repo_root/Proxmox Desktop/Api/Models/MachineData.cs" "$baseline/"
cat > "$baseline/Baseline.csproj" <<'PROJECT'
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net10.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>
</Project>
PROJECT

cd -- "$scratch"
rust-anything bridge "$baseline" MachineQuery.cs --out "$crate" --end-state scaffold
cp -- "$port_file" "$crate/src/port.rs"
cargo add --manifest-path "$crate/Cargo.toml" icu_casemap@2.2 icu_collator@2.2
rust-anything refresh "$crate"
rust-anything record "$crate" --inputs "$inputs_file"
cargo fmt --manifest-path "$crate/Cargo.toml"
rust-anything build "$crate"
rust-anything diff "$crate"
rust-anything gate "$crate"
