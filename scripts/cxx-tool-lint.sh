#!/usr/bin/env bash
# Formatting and static analysis of tools/cxx-regularize: clang-format with
# the style pinned in its .clang-format, and clang-tidy with its .clang-tidy
# and every warning an error, over the compile_commands.json of a CMake
# build. Run inside `nix develop .#cxx-regularize`, which provides the
# compiler, the LLVM and clang libraries and clang-tools of the same release.
set -euo pipefail
cd "$(dirname "$0")/.." || exit 1
tool=tools/cxx-regularize
build=${CXXR_BUILD_DIR:-target/cxx-regularize}

mapfile -t sources < <(find "$tool/src" -name '*.cpp' -o -name '*.hpp' | sort)
mapfile -t units < <(find "$tool/src" -name '*.cpp' | sort)

echo "== clang-format"
clang-format --dry-run -Werror "${sources[@]}"

echo "== build (-Wall -Wextra -Werror)"
cmake -S "$tool" -B "$build" -G Ninja -DCMAKE_BUILD_TYPE=Debug >/dev/null
ninja -C "$build"

echo "== clang-tidy"
# The nix build environment passes the LLVM and clang include directories
# in NIX_CFLAGS_COMPILE, not in the compile commands; clang-tidy needs them.
extra=()
read -r -a nix_flags <<<"${NIX_CFLAGS_COMPILE:-}"
for f in "${nix_flags[@]}"; do
  extra+=("--extra-arg=$f")
done
printf '%s\n' "${units[@]}" |
  xargs -P "$(nproc)" -I{} clang-tidy -p "$build" --quiet --warnings-as-errors='*' "${extra[@]}" {}
echo "== cxx-regularize lint passed"
