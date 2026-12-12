#!/usr/bin/env bash
# Runs the differential ledgers. Inside `nix develop .#e2e` the Scylla and
# Rust stages run too. Pass --update to record the current results.
set -euo pipefail
cd "$(dirname "$0")/.." || exit 1
if [ "${1:-}" = "--update" ]; then
  export CHARYBDIS_UPDATE_LEDGER=1
fi
mkdir -p corpus/ledger
cargo test -p charybdis --test ledger --test projects -- --nocapture --test-threads 1
