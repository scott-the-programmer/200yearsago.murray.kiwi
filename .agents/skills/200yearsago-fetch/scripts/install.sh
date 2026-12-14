#!/bin/sh
# Run on the Pi as the Compose project owner. Existing issues win races.
set -eu
src=${1:?provide incoming directory}
dst=${2:?provide data directory}
test -d "$src"
mkdir -p "$dst"
work=$(mktemp -d "$dst/.incoming.XXXXXXXX")
trap 'rm -f "$work/issue"; rmdir "$work"' EXIT
for file in "$src"/*.json; do
    name=${file##*/}
    case "$name" in
        [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9].json) ;;
        *) echo "Unexpected filename: $name" >&2; exit 1 ;;
    esac
    test -s "$file" && test ! -L "$file" || exit 1
    install -m 0644 "$file" "$work/issue"
    if ln "$work/issue" "$dst/$name" 2>/dev/null; then
        echo "Published $name"
    elif test -s "$dst/$name"; then
        echo "Skipped $name"
    else
        echo "Cannot publish $name" >&2
        exit 1
    fi
    rm "$work/issue"
done
