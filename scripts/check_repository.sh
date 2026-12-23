#!/usr/bin/env bash
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

check_release=false
install_tools=false
case "${1:-}" in
    '') ;;
    --release) check_release=true ;;
    --install-tools) install_tools=true ;;
    *) printf 'Usage: bash scripts/check_repository.sh [--release | --install-tools]\n' >&2; exit 1 ;;
esac
test "$#" -le 1

blood_version=$(sed -n 's/.*toolchain: "\([0-9.]*\)".*/\1/p' workspace.blood)
test -n "$blood_version"

if "$install_tools"; then
    installer=$(mktemp)
    trap 'rm -f "$installer"' EXIT
    curl --fail --silent --show-error --location --proto '=https' --output "$installer" \
        "https://raw.githubusercontent.com/anomalyco/blood/v$blood_version/tools/install/install.sh"
    sh "$installer" --version "$blood_version"
    cargo install jaq --version 3.1.1 --locked
    exit 0
fi

read -r _ installed _ <<<"$(blood --version)"
if [[ "$installed" != "$blood_version" ]]; then
    printf 'Required Blood version: %s. Installed version: %s\n' "$blood_version" "$installed" >&2
    exit 1
fi
command -v jaq >/dev/null
command -v uvx >/dev/null

readonly sqlfluff_package=sqlfluff==4.3.0
readonly sql_directory=packages/analysis/sql
python_paths=$(git ls-files --cached --others --exclude-standard -- '*.py' '*.pyi' '*.pyc' '*.pyo' '*.whl' pyproject.toml uv.lock .python-version)
if [ -n "$python_paths" ]; then
    printf 'Python files are prohibited:\n%s\n' "$python_paths" >&2
    exit 1
fi

bash scripts/generate_sql_resources.sh --check
uvx --from "$sqlfluff_package" sqlfluff lint "$sql_directory"
uvx --from "$sqlfluff_package" sqlfluff parse "$sql_directory" --format json --code-only |
    jaq -e 'all(.. | objects; has("wildcard_expression") | not)'

bash scripts/build_duckdb.sh
blood check
# The linter reports warnings with exit status 0.
findings=$(blood lint)
printf '%s\n' "$findings"
if grep -q ': warning lint\[' <<<"$findings"; then
    printf 'The linter reported warnings.\n' >&2
    exit 1
fi
blood test

mkdir -p target
cli_path=$PWD/target/deadlock-build-sync
blood build deadlock.cli.main -o "$cli_path"
blood build deadlock.research.main -o "$PWD/target/research"
./target/research --help >/dev/null
"$cli_path" --help >/dev/null
for command in sync build install status restore trace-summary; do
    "$cli_path" "$command" --help >/dev/null
done

if "$check_release"; then
    sh scripts/package_release.sh "$cli_path" "$(uname -m)-unknown-linux-gnu"
fi
printf 'Repository checks passed.\n'
