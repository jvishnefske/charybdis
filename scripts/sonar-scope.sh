#!/usr/bin/env bash
# Checks that sonar-project.properties partitions the repository: every tracked
# file is kept by exactly one of the two analysis sets, main code
# (sonar.sources minus sonar.exclusions) or test code (sonar.tests minus
# sonar.test.exclusions), so no file drops out of SonarCloud analysis and none
# is analysed twice. Every C and C++ file must be main code: the CFamily
# analyzer disregards sonar.tests, so one in the test set would get no
# analysis. Run from anywhere inside the repository.
set -euo pipefail
cd "$(dirname "$0")/.." || exit 1

# File types the CFamily analyzer reads.
readonly cfamily='\.(c|cc|cpp|cxx|h|hh|hpp|hxx|inl|ino|ipp|tpp)$'

# Prints the comma-separated entries of property $1, one per line, joining
# the backslash-continued lines of the properties file.
entries() {
  local prop=$1
  sed -e ':a' -e '/\\$/N; s/\\\n//; ta' sonar-project.properties |
    sed -n "s/^${prop}=//p" | tr ',' '\n' | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' |
    sed '/^$/d'
}

# Prints each Sonar path pattern read on stdin (**, * and ?) as an anchored
# extended regular expression. \x01 stands in for ** while * is rewritten.
to_regex() {
  sed -E -e 's/[].[^$+(){}|\\]/\\&/g' \
    -e 's#\*\*/#\x01/#g' -e 's#\*\*#\x01#g' \
    -e 's#\*#[^/]*#g' -e 's#\?#[^/]#g' \
    -e 's#\x01/#(.*/)?#g' -e 's#\x01#.*#g' \
    -e 's#^#^#' -e 's#$#$#'
}

mapfile -t sources < <(entries sonar.sources)
mapfile -t tests < <(entries sonar.tests)
mapfile -t main_excluded < <(entries sonar.exclusions | to_regex)
mapfile -t test_excluded < <(entries sonar.test.exclusions | to_regex)
if [[ ${#sources[@]} -eq 0 || ${#tests[@]} -eq 0 ]]; then
  echo "sonar-scope: no sonar.sources or sonar.tests entries found" >&2
  exit 1
fi

status=0
for entry in "${sources[@]}" "${tests[@]}"; do
  if [[ ! -e $entry ]]; then
    echo "sonar-scope: entry does not exist: $entry" >&2
    status=1
  fi
done

# Prints how many of the entries after the first argument hold the file
# named by the first argument.
covering() {
  local file=$1
  shift
  local entry
  local hits=0
  for entry in "$@"; do
    if [[ $file == "$entry" || $file == "$entry"/* ]]; then
      hits=$((hits + 1))
    fi
  done
  echo "$hits"
}

# Succeeds when the file named by the first argument matches one of the
# regular expressions after it.
matches() {
  local file=$1
  shift
  local regex
  for regex in "$@"; do
    if [[ $file =~ $regex ]]; then
      return 0
    fi
  done
  return 1
}

# Print the number of entries of main code (sonar.sources) or test code
# (sonar.tests) that hold the file named by the argument, or 0 when that
# set's exclusions drop it.
kept_as_main() {
  local file=$1
  if [[ ${#main_excluded[@]} -gt 0 ]] && matches "$file" "${main_excluded[@]}"; then
    echo 0
  else
    covering "$file" "${sources[@]}"
  fi
}

kept_as_test() {
  local file=$1
  if [[ ${#test_excluded[@]} -gt 0 ]] && matches "$file" "${test_excluded[@]}"; then
    echo 0
  else
    covering "$file" "${tests[@]}"
  fi
}

count=0
while IFS= read -r file; do
  count=$((count + 1))
  in_main=$(kept_as_main "$file")
  in_test=$(kept_as_test "$file")
  if [[ $in_main -gt 1 || $in_test -gt 1 ]]; then
    echo "sonar-scope: $file is under more than one entry of the same set" >&2
    status=1
  elif [[ $in_main -eq 1 && $in_test -eq 1 ]]; then
    echo "sonar-scope: $file is kept as both main and test code" >&2
    status=1
  elif [[ $in_main -eq 0 && $in_test -eq 0 ]]; then
    echo "sonar-scope: $file is kept by neither set, so SonarCloud never analyses it" >&2
    status=1
  elif [[ $file =~ $cfamily && $in_main -eq 0 ]]; then
    echo "sonar-scope: $file is C/C++ in the test set, which the CFamily analyzer skips" >&2
    status=1
  fi
done < <(git ls-files)

if [[ $status -eq 0 ]]; then
  echo "sonar-scope: $count tracked files, each kept by exactly one set; C and C++ are main code"
fi
exit "$status"
