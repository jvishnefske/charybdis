#!/usr/bin/env bash
# Builds and runs every program of the C++ corpus and records what it does.
#
#   corpus/cxx/check-corpus.sh [dir ...]     (default: s0 s1 external rewrite reject)
#
# Run inside the dev shell (`nix develop -c corpus/cxx/check-corpus.sh`).
#
# For each program of s0, s1, external and rewrite:
#   - it must compile with `clang++ -std=c++23 -Wall -Wextra -Werror`;
#   - it must terminate within one second; a program named abort_*.cpp must
#     die with SIGABRT, every other must exit with a status below 128;
#   - its stdout must be empty or end in a newline;
#   - stdout and the end are written to expected/<dir>/<name>.out: the
#     stdout bytes, then a final line `exit: <code>` or `signal: <n>`.
# For s0, s1 and external, the program is also built with
# `-fsanitize=undefined,address -fno-sanitize-recover`; that build must end
# the same way, print the same bytes, and print no sanitizer report.
#
# For each program of reject:
#   - its first two lines must be `// expect: R-CXX-<RULE>` and `// why: ...`;
#   - it must compile (warnings allowed), unless a line `// compiles: no`
#     says it is not meant to; if it compiles it is run and recorded like
#     the others (it must end within a second, by exit or signal).
#
# The script exits non-zero if any check fails.
#
# SPDX-License-Identifier: AGPL-3.0-or-later
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
runtime="$root/crates/charybdis-cxx/runtime"
build="${CXX_CORPUS_BUILD:-$root/target/cxx-corpus}"
cxx="${CXX:-clang++}"
flags=(-std=c++23 -Wall -Wextra -I "$runtime")
san=("-fsanitize=undefined,address" -fno-sanitize-recover=all -fno-omit-frame-pointer)

# Runs a binary with a one-second limit. Prints its status as `exit: <n>`,
# `signal: <n>` or `timeout`; stdout goes to $2, stderr to $3.
run_one() {
  local bin="$1" out="$2" err="$3" rc=0
  ulimit -c 0
  timeout 1 "$bin" >"$out" 2>"$err" </dev/null || rc=$?
  if [[ $rc -eq 124 ]]; then
    echo "timeout"
  elif [[ $rc -ge 128 ]]; then
    echo "signal: $((rc - 128))"
  else
    echo "exit: $rc"
  fi
}

# Checks one program; prints one line `PASS <dir>/<file>` or
# `FAIL <dir>/<file>: <reason>`.
check_one() {
  local dir="$1" file="$2"
  local name="${file%.cpp}"
  local src="$here/$dir/$file"
  local tmp="$build/$dir"
  local bin="$tmp/$name" log="$tmp/$name.log"
  local expected="$here/expected/$dir/$name.out"
  local fail=""
  mkdir -p "$tmp" "$here/expected/$dir"

  if [[ $dir == reject ]]; then
    local l1 l2
    l1="$(sed -n 1p "$src")"
    l2="$(sed -n 2p "$src")"
    if [[ ! $l1 =~ ^//\ expect:\ R-CXX-[A-Z0-9-]+$ ]] || [[ ! $l2 =~ ^//\ why:\ .+ ]]; then
      echo "FAIL $dir/$file: first two lines must be '// expect: R-CXX-...' and '// why: ...'"
      return
    fi
    if ! "$cxx" "${flags[@]}" "$src" -o "$bin" >"$log" 2>&1; then
      rm -f "$expected"
      if grep -q '^// compiles: no' "$src"; then
        echo "PASS $dir/$file (does not compile, as marked)"
      else
        echo "FAIL $dir/$file: does not compile (mark it '// compiles: no' if meant): $(head -c 300 "$log")"
      fi
      return
    fi
    if grep -q '^// compiles: no' "$src"; then
      echo "FAIL $dir/$file: marked '// compiles: no' but compiles"
      return
    fi
  else
    if ! "$cxx" "${flags[@]}" -Werror "$src" -o "$bin" >"$log" 2>&1; then
      echo "FAIL $dir/$file: does not compile cleanly: $(head -c 600 "$log")"
      return
    fi
  fi

  local status
  status="$(run_one "$bin" "$tmp/$name.stdout" "$tmp/$name.stderr")"
  {
    cat "$tmp/$name.stdout"
    echo "$status"
  } >"$expected"

  if [[ $status == timeout ]]; then
    fail="does not terminate within a second"
  elif [[ -s $tmp/$name.stdout && "$(tail -c 1 "$tmp/$name.stdout" | od -An -c | tr -d ' ')" != '\n' ]]; then
    fail="stdout does not end in a newline"
  elif [[ $dir != reject ]]; then
    if [[ $name == abort_* ]]; then
      [[ $status == "signal: 6" ]] || fail="expected SIGABRT, got '$status'"
    else
      [[ $status == exit:* ]] || fail="expected an exit, got '$status'"
    fi
  fi

  if [[ -z $fail && ($dir == s0 || $dir == s1 || $dir == external) ]]; then
    if ! "$cxx" "${flags[@]}" -Werror "${san[@]}" "$src" -o "$bin.san" >"$log" 2>&1; then
      fail="sanitizer build fails: $(head -c 300 "$log")"
    else
      local sstatus
      sstatus="$(ASAN_OPTIONS=detect_leaks=1:abort_on_error=0 UBSAN_OPTIONS=print_stacktrace=1 \
        run_one "$bin.san" "$tmp/$name.san.stdout" "$tmp/$name.san.stderr")"
      if grep -Eq 'runtime error|AddressSanitizer|LeakSanitizer|UndefinedBehaviorSanitizer' "$tmp/$name.san.stderr"; then
        fail="sanitizer report: $(head -c 300 "$tmp/$name.san.stderr")"
      elif [[ $sstatus != "$status" ]]; then
        fail="sanitizer build ends with '$sstatus', plain build with '$status'"
      elif ! cmp -s "$tmp/$name.stdout" "$tmp/$name.san.stdout"; then
        fail="sanitizer build prints different output"
      fi
    fi
  fi

  if [[ -n $fail ]]; then
    echo "FAIL $dir/$file: $fail"
  else
    echo "PASS $dir/$file ($status)"
  fi
}

if [[ ${1:-} == --one ]]; then
  check_one "$2" "$3"
  exit 0
fi

dirs=("$@")
if [[ ${#dirs[@]} -eq 0 ]]; then
  dirs=(s0 s1 external rewrite reject)
fi

jobs=()
for d in "${dirs[@]}"; do
  [[ -d $here/$d ]] || {
    echo "no directory $here/$d" >&2
    exit 2
  }
  # Expected outputs are regenerated from scratch for the directories run.
  rm -rf "${here:?}/expected/$d"
  for f in "$here/$d"/*.cpp; do
    [[ -e $f ]] || continue
    jobs+=("$d" "$(basename "$f")")
  done
done

results="$(printf '%s\0' "${jobs[@]}" | xargs -0 -n 2 -P "$(nproc)" "$0" --one | sort)"
echo "$results"
pass="$(grep -c '^PASS' <<<"$results" || true)"
fail="$(grep -c '^FAIL' <<<"$results" || true)"
echo "---"
echo "passed: $pass  failed: $fail"
[[ $fail -eq 0 ]]
