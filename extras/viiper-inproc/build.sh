#!/usr/bin/env bash
# Builds extras/DS4ZimaViiper-x64.dll: the pinned VIIPER source plus host/,
# as a C shared library. Needs Go (the version in VIIPER's go.mod; GOTOOLCHAIN
# fetches it) and x86_64-w64-mingw32-gcc.
# Usage: build.sh [--test-only]
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
extras="$(dirname "$here")"
source_zip="$extras/VIIPER-0.1.23-SOURCE.zip"
source_sha=d0f21218c6c25bbf27d0b7f00dea5693d556edb031f15ac55d50f0fb7bf9b1c0
echo "$source_sha  $source_zip" | sha256sum --check --quiet

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
unzip -q "$source_zip" -d "$work"
tree="$(echo "$work"/VIIPER-*)"
mkdir "$tree/cmd/ds4zimahost"
cp "$here"/host/*.go "$tree/cmd/ds4zimahost/"
cd "$tree"

export GOTOOLCHAIN="go$(sed -n 's/^go //p' go.mod)"
export GOFLAGS=-mod=readonly
go test ./cmd/ds4zimahost
[ "${1:-}" = "--test-only" ] && exit 0

output="$extras/DS4ZimaViiper-x64.dll"
CGO_ENABLED=1 GOOS=windows GOARCH=amd64 CC=x86_64-w64-mingw32-gcc \
    CGO_LDFLAGS="-Wl,--no-insert-timestamp -static-libgcc" \
    go build -buildmode=c-shared -tags release -trimpath -buildvcs=false \
    -ldflags "-s -w -buildid=" -o "$work/DS4ZimaViiper.dll" ./cmd/ds4zimahost
cp "$work/DS4ZimaViiper.dll" "$output"
(cd "$extras" && sha256sum --binary DS4ZimaViiper-x64.dll > DS4ZimaViiper-x64.dll.sha256)
cat "$output.sha256"
echo "Update ViiperSetupManager.SupportedViiperDllSha256 to this hash."
