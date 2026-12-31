#!/bin/sh
set -eu
cd "$(dirname "$0")"
if [ -z "${BLOOD_CC:-}" ] && pkg-config --exists gtk+-3.0; then
    export BLOOD_CC="$PWD/tools/gtk-clang"
fi
case "${1:-build}" in
    test) blood check && blood test && blood lint ;;
    build) blood build npb.main -o npb ;;
    dev) blood build npb.main --dev -o npb ;;
    *) echo "Uso: ./build.sh [build|dev|test]" >&2; exit 2 ;;
esac
