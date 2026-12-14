#!/usr/bin/env bash
# Runs the C++ track's differential ledger (corpus/cxx -> corpus/ledger/cxx.txt)
# and the behavioural property test over generated programs (L2), which
# needs both toolchains and is ignored by plain `cargo test`. Use inside
# `nix develop`. Pass --update to record the current results.
set -euo pipefail
cd "$(dirname "$0")/.." || exit 1
if [ "${1:-}" = "--update" ]; then
  export CHARYBDIS_UPDATE_LEDGER=1
fi
mkdir -p corpus/ledger
cargo test --release -p charybdis-cxx --test cxx_ledger -- --nocapture
# L2 on generated programs: CHARYBDIS_PROP_CASES programs (default 300).
cargo test --release -p charybdis-cxx --test gen_laws -- --ignored --nocapture prop_l2
