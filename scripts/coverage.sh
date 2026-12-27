#!/usr/bin/env bash
# Line-coverage gate. The floor is the measured value rounded down and only
# ratchets up; never lower it to get green. Last measured: 95.18 % of
# 22,429 lines (2026-12-14, with the C++ track).
#
# Also writes lcov.info, the report the SonarCloud scan reads
# (sonar-project.properties), and prints the summary.
set -euo pipefail
FLOOR=95
cargo llvm-cov --workspace --locked --fail-under-lines "$FLOOR" --lcov --output-path lcov.info
cargo llvm-cov report --summary-only
