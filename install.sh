#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Jason Ish

# Keep the installation in a function so Bash reads it all before running it
# when the script is piped from curl.
install_ebxr() (
    set -euo pipefail

    local release=https://github.com/EveBox/ebxr/releases/latest/download
    local bin_dir="${HOME:?HOME must be set}/.local/bin"
    local os arch archive tmp
    os=$(uname -s)
    arch=$(uname -m)
    case "$os/$arch" in
        Linux/x86_64|Linux/amd64) arch=x86_64 ;;
        Linux/aarch64|Linux/arm64) arch=aarch64 ;;
        *) echo "ebxr does not provide a binary for $os $arch." >&2; exit 1 ;;
    esac
    archive="ebxr-$arch-unknown-linux-musl.tar.gz"

    # Stage on the same filesystem so a failed update leaves the old binary intact.
    mkdir -p "$bin_dir"
    tmp=$(mktemp -d "$bin_dir/.ebxr-install.XXXXXXXX")
    trap 'rm -rf -- "$tmp"' EXIT
    cd "$tmp"

    echo "Downloading $archive from the latest ebxr release..."
    for file in SHA256SUMS "$archive"; do
        curl -q --proto '=https' --retry 3 -fsSL -o "$file" "$release/$file"
    done

    local expected actual
    expected=$(awk -v name="$archive" '$2 == name { print $1 }' SHA256SUMS)
    actual=$(sha256sum "$archive")
    if [[ ! $expected =~ ^[0-9a-f]{64}$ || ${actual%% *} != "$expected" ]]; then
        echo "SHA-256 verification failed for $archive." >&2
        exit 1
    fi

    tar -xOzf "$archive" ebxr > ebxr
    if [[ ! -s ebxr ]]; then
        echo "The release archive contains no executable." >&2
        exit 1
    fi
    chmod 755 ebxr
    mv -fT ebxr "$bin_dir/ebxr"
    echo "Installed $bin_dir/ebxr"
    if [[ :${PATH:-}: != *":$bin_dir:"* ]]; then
        echo 'To use ebxr, add this line to your shell profile:'
        echo 'export PATH="$HOME/.local/bin:$PATH"'
    fi
)

install_ebxr
