#!/usr/bin/env bash
# Reruns the C++/Rust bijection measurements (Q2/Q3 slice + errors + JSON
# parser, Q5, Q6). Use inside `nix develop`. Tables go to stdout.
set -u
cd "$(dirname "$0")/../.." || exit 1
cargo build --release -q -p cxx-rust-exp || exit 1
R=target/release/exp_runner; C=experiments/cxx-rust/corpus
echo "# tools: $(clang++ --version | head -1); $(rustc --version)"
echo "## Q1 groups"; experiments/cxx-rust/q1-twins.sh
echo "## Q2/Q3 slice: spike-rd (hand-written RD) vs spike-clang (JSON AST)"
for sp in rd clang; do
  ok=0; n=0
  for f in "$C"/slice/*.cpp; do
    n=$((n+1))
    if [[ $sp == rd ]]; then out=$("$R" spike-rd "$f" 2>&1); else out=$("$R" spike-clang "$f" "$C" 2>&1); fi
    echo "$sp $(basename "$f"): $out"
    case "$out" in
      ok*) ok=$((ok+1)) ;;
      *) ;;
    esac
  done
  echo "spike-$sp: $ok/$n round-trip (IR1==IR2==IR3, R1==R2, 0 unsafe)"
done
echo "## Q2 located errors (spike-rd)"
e=0; n=0
for f in "$C"/errors/*.cpp; do
  n=$((n+1))
  out=$("$R" spike-rd "$f" 2>&1 >/dev/null | head -1)
  echo "$(basename "$f"): $out"
  case "$out" in
    *"$(basename "$f")":[0-9]*) e=$((e+1)) ;;
    *) ;;
  esac
done
echo "located: $e/$n"
echo "## Q6 JSON parser (566 LOC)"
"$R" spike-rd "$C"/bench_json_parser.cpp
TIMEFORMAT="rd wall: %Rs"; time "$R" spike-rd "$C"/bench_json_parser.cpp >/dev/null
echo "## Q5 C corpus as C++"
experiments/cxx-rust/q5/c-as-cxx.sh
echo "## Q4 arithmetic bench (200M iters)"
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
clang++ -O2 -std=c++17 "$C"/bench_arith/bench_arith.cpp -o "$d/a" && "$d/a"
rustc -O "$C"/bench_arith/bench_arith.rs -o "$d/b" 2>/dev/null && "$d/b"
