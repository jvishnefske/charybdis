#!/usr/bin/env bash
# Runs every merge gate locally, in CI order. Use inside `nix develop`.
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== Format"
cargo fmt --all --check
echo "== Lint"
cargo clippy --workspace --all-targets --locked -- -D warnings
echo "== Tests"
cargo test --workspace --locked
echo "== Coverage"
./scripts/coverage.sh
echo "== all gates passed"
