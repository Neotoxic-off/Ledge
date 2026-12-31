#!/usr/bin/env bash
# Prints the licences of every library that Ledge is built with, for the release.
set -euo pipefail
shopt -s nullglob nocaseglob

cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc |
    jq -r '.packages[] | select(.source != null) | [.name, .version, .license // "see below", .manifest_path] | @tsv' |
    tr -d '\r' |
    while IFS=$'\t' read -r name version license manifest; do
        printf '\n===== %s %s (%s)\n' "$name" "$version" "$license"
        folder="$(dirname "${manifest//\\//}")"
        for file in "$folder"/{license,copying,notice,copyright}*; do
            if [[ -f "$file" ]]; then
                printf '\n'
                cat "$file"
            fi
        done
    done
