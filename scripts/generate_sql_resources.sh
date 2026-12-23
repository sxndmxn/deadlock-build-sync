#!/usr/bin/env bash
# Writes the SQL files into a Blood source file, because Blood cannot include a file at build time.
# With --check, the script reports a stale source file and does not change it.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/../packages/analysis"

output=sql_resources.blood
generated=$(mktemp)
trap 'rm -f "$generated"' EXIT
{
    printf '// scripts/generate_sql_resources.sh writes this file. Change the files in sql, not this file.\n'
    printf 'namespace deadlock.analysis\n'
    for path in sql/builds/*.sql sql/extract/*.sql; do
        name=$(basename "$path" .sql)
        # The marker keeps the final line feeds that a command substitution removes.
        text=$(cat "$path"; printf .)
        printf '\nconst %s: str = r##"%s"##\n' "${name^^}" "${text%.}"
    done
    printf '\n/// The extraction SQL files in the order of their fingerprint.\n'
    printf 'pub fn extraction_sql_files() -> Vec<(str, str)> {\n    [\n'
    for path in sql/extract/*.sql; do
        name=$(basename "$path" .sql)
        printf '        ("%s", %s),\n' "$path" "${name^^}"
    done
    printf '    ]\n}\n'
} >"$generated"

if [[ ${1:-} == --check ]]; then
    cmp "$generated" "$output"
else
    cp "$generated" "$output"
fi
