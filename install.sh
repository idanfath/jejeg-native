#!/bin/sh
set -eu
main() {
    [ "$(uname -sm)" = "Linux x86_64" ] || { echo "Jejeg needs Linux on a 64-bit Intel or AMD computer." >&2; exit 1; }
    grep -qw avx2 /proc/cpuinfo || { echo "This processor is too old for Jejeg (no AVX2)." >&2; exit 1; }
    from=https://github.com/idanfath/jejeg-native/releases/latest/download
    dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
    cd "$dir"
    curl -fsSLO "$from/jejeg-linux-x86_64.tar.gz"
    curl -fsSLO "$from/SHA256SUMS"
    grep ' jejeg-linux-x86_64.tar.gz$' SHA256SUMS | sha256sum -c --quiet -
    tar -xzf jejeg-linux-x86_64.tar.gz
    ./jejeg/jejeg install
}
main
