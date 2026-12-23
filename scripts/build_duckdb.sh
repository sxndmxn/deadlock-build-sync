#!/usr/bin/env bash
# Builds the pinned DuckDB as static libraries for packages/duckdb.
# The source is the archive of the libduckdb-sys crate, which has the amalgamated DuckDB 2.0.0 sources.
# DUCKDB_ARCHIVE selects a local copy of the archive. DUCKDB_JOBS limits the parallel compilers.
set -euo pipefail

readonly version=1.20000.0
readonly sha256=ac1dcdcfde48e11bbd46112ed3b0423acd8c644413b3891e7be8104edce7fdda
readonly url=https://static.crates.io/crates/libduckdb-sys/libduckdb-sys-$version.crate

cd "$(dirname "$0")/.."
native=$PWD/packages/duckdb/native
work=$PWD/target/duckdb
stamp=$native/lib/source.sha256
if [[ -f $stamp && $(<"$stamp") == "$sha256" ]]; then
    printf 'DuckDB is ready: %s\n' "$native/lib"
    exit 0
fi

mkdir -p "$work" "$native/lib" "$native/include"
archive=${DUCKDB_ARCHIVE:-$work/libduckdb-sys-$version.crate}
if [[ ! -f $archive ]]; then
    curl --fail --location --proto '=https' --output "$archive.part" "$url"
    mv "$archive.part" "$archive"
fi
printf '%s  %s\n' "$sha256" "$archive" | sha256sum --check --quiet
tar -C "$work" -xzf "$archive" "libduckdb-sys-$version/duckdb.tar.gz"
tar -C "$work" -xzf "$work/libduckdb-sys-$version/duckdb.tar.gz"

export compiler=${CXX:-c++} work
source=$work/duckdb
loader=duckdb/extension/loader
{
    printf '%s\n' -O3 -fPIC -ffunction-sections -fdata-sections -std=c++17 -w -DNDEBUG '-DDUCKDB_VERSION="\"v2.0.0\""' \
        -DDUCKDB_EXTENSION_AUTOINSTALL_DEFAULT=1 -DDUCKDB_EXTENSION_AUTOLOAD_DEFAULT=1
    jaq -r '.extensions | keys[] | "-DDUCKDB_EXTENSION_\(ascii_upcase)_LINKED=1"' "$source/manifest.json"
    jaq -r '[.base, .extensions[]] | map(.include_dirs[]) | unique[] | "-I\(.)"' "$source/manifest.json" | sed "s#^-I#-I$source/#"
} >"$work/flags"

# Extension objects register through this symbol, which the linker keeps because the session code uses it.
printf '#include "static_extension_autoregister.cpp"\nextern "C" int duckdb_rs_static_extension_autoregister = 1;\n' \
    >"$work/autoregister.cpp"
"$compiler" "@$work/flags" -I"$work/$loader" -c "$work/autoregister.cpp" -o "$work/autoregister.o"

rm -rf "$work/objects"
mkdir "$work/objects"
compile() {
    "$compiler" "@$work/flags" -c "$work/$1" -o "$work/objects/${1//\//_}.o"
}
export -f compile
jaq -r '[.base, .extensions[]] | map(.cpp_files[]) | unique[]' "$source/manifest.json" |
    grep -v "^$loader/static_extension_autoregister.cpp$" |
    xargs -P "${DUCKDB_JOBS:-$(nproc)}" -I{} bash -c 'compile "$1"' _ {}

rm -f "$native"/lib/*.a
ar rcs "$native/lib/libduckdb.a" "$work"/objects/*.o
ar rcs "$native/lib/libduckdb_static_extension_autoregister.a" "$work/autoregister.o"
cp "$source/src/include/duckdb.h" "$native/include/duckdb.h"
printf '%s\n' "$sha256" >"$stamp"
rm -rf "$work"
printf 'DuckDB is ready: %s\n' "$native/lib"
