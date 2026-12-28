#!/usr/bin/env bash
# Native two-pass LLVM PGO. Run under Bash or Git Bash with llvm-tools-preview.
set -euo pipefail
cd "$(dirname "$0")/.."
host=$(rustc -vV | awk '/^host:/ {print $2}' | tr -d '\r')
ext=
native_path() { printf '%s' "$1"; }
if [[ $host == *windows-msvc ]]; then
    ext=.exe
    native_path() { cygpath -am "$1"; }
fi
sysroot=$(rustc --print sysroot | tr -d '\r')
tool="${LLVM_PROFDATA:-$sysroot/lib/rustlib/$host/bin/llvm-profdata$ext}"
"$tool" --version
mkdir -p target
run=$(mktemp -d "$PWD/target/pgo.XXXXXXXX")
mkdir "$run/raw" "$run/work"
target_dir="${CARGO_TARGET_DIR:-$PWD/target}"
bin="$target_dir/$host/release"
build() {
    RUSTFLAGS="$1" cargo build --locked --release --workspace --features mpv --target "$host"
}
# Keep MSYS from translating LLVM's format strings or drive names.
export MSYS2_ARG_CONV_EXCL='-Cprofile-'
build "-Cprofile-generate=$(native_path "$run/raw")"
cp "$bin/np-ui$ext" "$bin/np-cli$ext" tests/fixtures/room9.zip "$run/work"
(
    cd "$run/work"
    export LLVM_PROFILE_FILE="$(native_path "$run/raw")/ui-%m.profraw"
    "./np-ui$ext" --bench-ui
    export LLVM_PROFILE_FILE="$(native_path "$run/raw")/cli-%m.profraw"
    "./np-cli$ext" --help
    "./np-cli$ext" import-backup room9.zip
    "./np-cli$ext" export-backup copy.zip
    "./np-cli$ext" import-backup copy.zip
)
for exe in ui cli; do
    files=("$run/raw/$exe-"*.profraw)
    test -s "${files[0]}" || { echo "No profile for $exe" >&2; exit 1; }
done
"$tool" merge -o "$run/merged.profdata" "$run/raw"
"$tool" show "$run/merged.profdata"
build "-Cprofile-use=$(native_path "$run/merged.profdata")"
"$bin/np-ui$ext" --bench-ui
mkdir -p target/release
cp "$bin/np-ui$ext" "$bin/np-cli$ext" target/release/
