#!/bin/sh
# Verifies the optional racing line generator, synthetic route tests and
# 32-bit MinGW Direct3D9 ASI build under extras/ideal-line.
set -eu

REPO=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
SRC="$REPO/extras/ideal-line"

out=$(mktemp -d)
cleanup() {
  rm -rf "$out"
}
trap cleanup EXIT INT TERM

if command -v rustc >/dev/null 2>&1; then
  rustc --edition 2024 -D warnings --test "$SRC/generate.rs" -o "$out/unit"
  "$out/unit"
  rustc --edition 2024 -D warnings -O "$SRC/generate.rs" -o "$out/generate"
else
  echo "ideal-line.sh: skipped rustc checks (rustc not on PATH)"
fi

if command -v g++ >/dev/null 2>&1; then
  g++ -std=c++17 -Wall -Wextra -Werror -O2 "$SRC/test.cpp" -o "$out/check"
  "$out/check"
else
  echo "ideal-line.sh: skipped g++ check (g++ not on PATH)"
fi

if command -v i686-w64-mingw32-g++ >/dev/null 2>&1; then
  i686-w64-mingw32-g++ -std=c++17 -Wall -Wextra -Werror -O2 -static -shared -s \
    "$SRC/IdealLine.cpp" -o "$out/IdealLine.asi" \
    -lgdi32 -lxinput1_4 -ladvapi32
  [ -s "$out/IdealLine.asi" ]
else
  echo "ideal-line.sh: skipped MinGW ASI build (i686-w64-mingw32-g++ not on PATH)"
fi
