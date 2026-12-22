#!/usr/bin/env bash
# Q1: per group, how many micro programs parse with clang++ and have a safe
# Rust twin (no `unsafe`) with identical stdout+exit. Run inside `nix develop`.
set -u
cd "$(dirname "$0")/../../corpus/cxx-subset-micro" || exit 1
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
tp=0; tt=0; tn=0
for g in [0-9]*/; do
  n=0; p=0; t=0
  for f in "$g"*.cpp; do
    n=$((n+1)); b=${f%.cpp}
    if ! clang++ -std=c++17 -fsyntax-only "$f" 2>/dev/null; then continue; fi
    p=$((p+1))
    [[ -f "$b.rs" ]] || continue
    grep -q unsafe "$b.rs" && continue
    clang++ -std=c++17 -w -D_GLIBCXX_ASSERTIONS "$f" -o "$d/c" 2>/dev/null || continue
    rustc -O --edition 2021 "$b.rs" -o "$d/r" 2>/dev/null || continue
    "$d/c" >"$d/c.o" 2>/dev/null; ce=$?; "$d/r" >"$d/r.o" 2>/dev/null; re=$?
    cmp -s "$d/c.o" "$d/r.o" && [[ $ce == "$re" ]] && t=$((t+1))
  done
  printf '%-28s programs=%d parses=%d safe_twin_same=%d\n' "${g%/}" $n $p $t
  tn=$((tn+n)); tp=$((tp+p)); tt=$((tt+t))
done
echo "TOTAL programs=$tn parses=$tp safe_twin_same=$tt"
