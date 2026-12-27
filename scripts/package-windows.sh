#!/usr/bin/env bash
# Packages the portable Windows edition: Rustatio.exe and the portable.flag file that keeps
# every file of the app in a data folder beside it.
# Usage: package-windows.sh <path to rustatio-desktop.exe> <x64|arm64> <archive.zip>
set -euo pipefail

exe=$1
arch=$2
archive=$3

# Refuse an executable of the wrong architecture. The offset at 0x3c points to the four-byte PE
# signature, followed by the machine type.
offset=$(od -An -tu4 -j60 -N4 "$exe" | tr -d ' ')
machine=$(od -An -tx2 -j"$((offset + 4))" -N2 "$exe" | tr -d ' ')
case "$arch:$machine" in
  x64:8664 | arm64:aa64) ;;
  *)
    echo "Unexpected PE machine type $machine for $arch" >&2
    exit 1
    ;;
esac

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp "$exe" "$stage/Rustatio.exe"
touch "$stage/portable.flag"
(cd "$stage" && 7z a -tzip portable.zip Rustatio.exe portable.flag > /dev/null)
mv "$stage/portable.zip" "$archive"
echo "Packaged $archive"
