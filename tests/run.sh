#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$PWD
workers=${JEJEG_TEST_WORKERS:-4}

usage() {
    echo "usage: tests/run.sh                 everything this version should do" >&2
    echo "       tests/run.sh compare COMMIT  the same behaviour, looks, detection and speed as COMMIT" >&2
    exit 2
}

pytest() {
    (cd tests/e2e && PYTHONDONTWRITEBYTECODE=1 uv run -q --no-project --python 3.12 --with-requirements requirements.txt pytest "$@")
}

build() {
    cargo build --release --workspace --locked
    export JEJEG_PROGRAMS="$root/target/release"
}

reference() {
    commit=$(git rev-parse --verify "$1^{commit}")
    export JEJEG_REFERENCE="$root/target/reference/$commit"
    [ -x "$JEJEG_REFERENCE/jejeg-app" ] && return
    source=$root/target/reference/source
    rm -rf "$source"
    mkdir -p "$source" "$JEJEG_REFERENCE"
    git archive "$commit" | tar -x -C "$source"
    (cd "$source" && CARGO_TARGET_DIR="$root/target/reference/build" cargo build --release --workspace --locked)
    cp target/reference/build/release/jejeg target/reference/build/release/jejeg-app "$JEJEG_REFERENCE"
}

case "${1:-}" in
"")
    cargo test --release --workspace --locked
    build
    pytest -n "$workers" --ignore compare.py
    ;;
compare)
    [ $# -ge 2 ] || usage
    build
    reference "$2"
    shift 2
    recordings=${XDG_DATA_HOME:-$HOME/.local/share}/jejeg/recordings
    export JEJEG_RECORDINGS="${JEJEG_RECORDINGS:-$recordings}"
    pytest -n "$workers" -m "not performance" compare.py "$@"
    pytest -s -m performance compare.py "$@"
    ;;
*) usage ;;
esac
