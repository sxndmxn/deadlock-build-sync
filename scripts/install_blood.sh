#!/bin/sh
# Installs the Blood version that workspace.blood pins.
# This step is not a Blood program, because it runs before the Blood compiler exists.
set -eu

cd "$(dirname "$0")/.."
version=$(sed -n 's/.*toolchain: "\([0-9.]*\)".*/\1/p' workspace.blood)
test -n "$version"
installer=$(mktemp)
trap 'rm -f "$installer"' EXIT
curl --fail --silent --show-error --location --proto '=https' --output "$installer" \
    "https://raw.githubusercontent.com/anomalyco/blood/v$version/tools/install/install.sh"
sh "$installer" --version "$version"
