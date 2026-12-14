#!/usr/bin/env bash
# Runs every merge gate locally, in CI order. Use inside `nix develop`.
set -euo pipefail
cd "$(dirname "$0")/.." || exit 1
echo "== Format"
cargo fmt --all --check
echo "== Lint"
cargo clippy --workspace --all-targets --locked -- -D warnings
shellcheck --severity=style scripts/*.sh corpus/cxx/check-corpus.sh
echo "== C++ rewriter (tools/cxx-regularize)"
nix develop .#cxx-regularize -c ./scripts/cxx-tool-lint.sh
echo "== Tests"
cargo test --workspace --locked
echo "== Coverage"
./scripts/coverage.sh
echo "== all gates passed"
