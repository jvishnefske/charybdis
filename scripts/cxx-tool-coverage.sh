#!/usr/bin/env bash
# Line coverage of tools/cxx-regularize, in two steps around the test suite:
#
#   build   build the tool with gcov instrumentation in target/cxx-coverage.
#           Then run the suite with CHARYBDIS_CXX_REGULARIZE pointing at
#           target/cxx-coverage/cxx-regularize, so every run of the tool by
#           a test adds to its counts.
#   report  gcovr over those counts, into coverage-cxx.xml (the SonarQube
#           generic coverage format that sonar-project.properties names).
#
# Run inside `nix develop .#cxx-regularize`, which provides the compiler, the
# LLVM and clang libraries, gcovr and the llvm-cov that reads clang's gcov
# data. CI runs it in the Coverage job (.github/workflows/ci.yml).
set -euo pipefail
cd "$(dirname "$0")/.." || exit 1
tool=tools/cxx-regularize
build=${CXXR_COVERAGE_DIR:-target/cxx-coverage}

case ${1:-} in
build)
  # Release, as nix/cxx-regularize.nix builds the tool the suite normally
  # runs, so the measured tool differs from it by the instrumentation alone.
  # The suite runs the tool in parallel processes that update the same
  # counters; -fprofile-update=atomic keeps those updates from being lost.
  cmake -S "$tool" -B "$build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    "-DCMAKE_CXX_FLAGS=--coverage -fprofile-update=atomic" >/dev/null
  ninja -C "$build"
  # Counts left by an earlier run would be added to the next one's.
  find "$build" -name '*.gcda' -delete
  ;;
report)
  # Only the tool's own sources: the LLVM and clang headers it includes are
  # compiled into the same objects.
  gcovr --root . --gcov-executable 'llvm-cov gcov' --filter "$tool/src/" \
    --sonarqube coverage-cxx.xml --print-summary "$build"
  ;;
*)
  echo "usage: $0 build|report" >&2
  exit 2
  ;;
esac
