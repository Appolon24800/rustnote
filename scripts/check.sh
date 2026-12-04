#!/usr/bin/env bash
# Formats, lints and tests the workspace, or the packages given as arguments:
#
#   scripts/check.sh [package...]
#
# Clippy treats warnings as errors. Packages that are still being written can
# be left out until they are clean.

set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

clippy=(cargo clippy --all-targets -- -D warnings)
test=(cargo test)
for package in "$@"; do
    clippy+=(-p "$package")
    test+=(-p "$package")
done

cargo fmt --all -- --check
"${clippy[@]}"
"${test[@]}"
