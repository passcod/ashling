#!/usr/bin/env bash
# Fetches what the server needs of Copilot's runtime into the folder given. The version and its
# hash are those the SDK was published with.
set -euo pipefail

to=$1
sdk=$(cargo metadata --format-version 1 --locked |
	jq -r '.packages[] | select(.name == "copilot-sdk") | .manifest_path | rtrimstr("/Cargo.toml")')
pins=$sdk/cli-version-in-process.txt
version=$(sed -n 's/^version=//p' "$pins")
release=$(sed -n 's/^release-url=//p' "$pins")
release=${release:-https://github.com/github/copilot-cli/releases/download/v$version}
hash=$(sed -n 's/^copilot-linux-x64=//p' "$pins")

archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl --fail --silent --show-error --location --retry 3 --output "$archive" \
	"$release/github-copilot-$version-linux-x64.tgz"
echo "$hash  $archive" | sha256sum --check --quiet
mkdir -p "$to"
wanted=$(tar --list --gzip --file "$archive" | grep -E '/(copilot-runtime|runtime\.node)$')
# shellcheck disable=SC2086 -- one name to a word
tar --extract --gzip --file "$archive" --directory "$to" --transform 's|.*/||' $wanted
