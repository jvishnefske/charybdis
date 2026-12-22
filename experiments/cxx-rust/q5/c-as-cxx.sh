#!/usr/bin/env bash
# Q5: how many single-file C corpus programs compile as C++17 unchanged, and
# do they print/exit the same as the C build? Run inside `nix develop`.
set -u
cd "$(dirname "$0")/../../.." || exit 1
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
n=0; cxx_ok=0; same=0
printf '%-40s %-8s %-8s\n' file c++-compile same-output
for f in corpus/programs/*.c corpus/scylla-unit/*.c; do
  n=$((n+1)); inc="-I$(dirname "$f")"
  if ! clang -w -std=c11 "$inc" "$f" -o "$tmp/c" 2>/dev/null; then printf '%-40s %-8s %s\n' "$f" skip "(C build fails/needs more files)"; n=$((n-1)); continue; fi
  "$tmp/c" >"$tmp/c.out" 2>/dev/null; ce=$?
  if clang++ -w -std=c++17 "$inc" -x c++ "$f" -o "$tmp/x" 2>"$tmp/err"; then
    cxx_ok=$((cxx_ok+1)); "$tmp/x" >"$tmp/x.out" 2>/dev/null; xe=$?
    if cmp -s "$tmp/c.out" "$tmp/x.out" && [[ $ce == "$xe" ]]; then same=$((same+1)); s=yes; else s=NO; fi
    printf '%-40s %-8s %s\n' "$f" yes $s
  else
    printf '%-40s %-8s %s\n' "$f" no "$(grep -m1 error: "$tmp/err" | sed 's/.*error: //')"
  fi
done
echo "programs=$n compile_as_cxx=$cxx_ok same_behaviour=$same"
