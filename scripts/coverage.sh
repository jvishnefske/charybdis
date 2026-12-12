#!/usr/bin/env bash
# Line-coverage gate. The floor is the measured value rounded down and only
# ratchets up; never lower it to get green.
set -euo pipefail
FLOOR=95
cargo llvm-cov --workspace --locked --fail-under-lines "$FLOOR" --summary-only
