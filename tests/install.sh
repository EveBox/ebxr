#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Jason Ish
set -euo pipefail

# Exercise the documented pipe against a local copy of the release assets.
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/test home"
export RELEASE="$tmp/release"
export PATH="$tmp:$PATH"
archive=$(basename "$1")
mkdir "$RELEASE"
cp "$1" "$RELEASE/$archive"
cp install.sh "$RELEASE/"
(cd "$RELEASE" && sha256sum install.sh "$archive" > SHA256SUMS)

cat > "$tmp/curl" <<'MOCK'
#!/usr/bin/env bash
set -eu
url=${!#}
name=${url##*/}
[[ $url == "https://github.com/EveBox/ebxr/releases/latest/download/$name" ]]
if [[ $name == install.sh ]]; then
    cat "$RELEASE/install.sh"
else
    while [[ $1 != -o ]]; do shift; done
    cp "$RELEASE/$name" "$2"
fi
MOCK
chmod +x "$tmp/curl"

run_installer() {
    curl -fsSL https://github.com/EveBox/ebxr/releases/latest/download/install.sh | bash
}

binary="$HOME/.local/bin/ebxr"
run_installer
"$binary" --version
tar -xOzf "$1" ebxr | cmp - "$binary"

echo old > "$binary"
printf 'corrupt' >> "$RELEASE/$archive"
if run_installer > "$tmp/output" 2>&1; then
    echo "The installer accepted a bad checksum" >&2
    exit 1
fi
grep -q 'SHA-256 verification failed' "$tmp/output"
[[ $(cat "$binary") == old ]]

cp "$1" "$RELEASE/$archive"
run_installer
tar -xOzf "$1" ebxr | cmp - "$binary"
! compgen -G "$HOME/.local/bin/.ebxr-install.*" > /dev/null
