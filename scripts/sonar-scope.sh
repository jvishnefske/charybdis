#!/usr/bin/env bash
# Checks that sonar-project.properties partitions the repository: every tracked
# file lies under exactly one entry of sonar.sources or sonar.tests, so no file
# drops out of SonarCloud analysis and none is analysed twice. Run from
# anywhere inside the repository.
set -euo pipefail
cd "$(dirname "$0")/.." || exit 1

# Prints the comma-separated entries of property $1, one per line, joining
# the backslash-continued lines of the properties file.
entries() {
  local prop=$1
  sed -e ':a' -e '/\\$/N; s/\\\n//; ta' sonar-project.properties |
    sed -n "s/^${prop}=//p" | tr ',' '\n' | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' |
    sed '/^$/d'
}

mapfile -t scope < <({ entries sonar.sources; entries sonar.tests; })
if [[ ${#scope[@]} -eq 0 ]]; then
  echo "sonar-scope: no sonar.sources or sonar.tests entries found" >&2
  exit 1
fi

status=0
for entry in "${scope[@]}"; do
  if [[ ! -e $entry ]]; then
    echo "sonar-scope: entry does not exist: $entry" >&2
    status=1
  fi
done

while IFS= read -r file; do
  hits=0
  for entry in "${scope[@]}"; do
    if [[ $file == "$entry" || $file == "$entry"/* ]]; then
      hits=$((hits + 1))
    fi
  done
  if [[ $hits -ne 1 ]]; then
    echo "sonar-scope: $file is covered by $hits entries (want exactly 1)" >&2
    status=1
  fi
done < <(git ls-files)

if [[ $status -eq 0 ]]; then
  echo "sonar-scope: $(git ls-files | wc -l) tracked files, each in exactly one scope entry"
fi
exit "$status"
