# Optional racing line for single-player stages

This developer preview adds driving advice to the road. It leaves the controls,
physics, records and save file alone. Blue suggests acceleration, yellow
suggests easing off, orange signals moderate braking and red signals hard
braking. The
estimates assume a Focus WRC and typical grip for each surface. Weather, tyres
and damage can change how much room you need.

Pause the game and press **Y** on the first XInput pad or **F6** on the
keyboard. The pause label shows **IDEAL LINE ON/OFF**. Each country remembers
its own setting. The line starts enabled when the add-on is installed. Outside
pause, Y keeps the game's camera binding.

## Build and try it

This is a separate experiment for contributors. The launcher package and its
defaults are unchanged. You need your own PC copy. Start it once with the
launcher, then close the game. Use only the launcher's private runtime folder
containing `.cmr3-manifest`, `Rally_3PC.exe` and the bundled ASI loader.
The module checks the executable against the SHA-256 for DRM-free 1.1 variant
B in `edition.rs` and stays inactive on other builds. Use single-player mode.

From this directory on Linux, use Rust 1.95 or later, a C++17 compiler and
32-bit MinGW-w64. Set `CMR3_GAME` to the original game directory. Use the
actual capitalization of `Data/Tracks` on your system. Pick a fresh output
directory outside the game and source trees.

```sh
out=$(mktemp -d)
rustc --edition 2024 -O generate.rs -o "$out/generate"
"$out/generate" "$CMR3_GAME/Data/Tracks" "$out/Lines"
i686-w64-mingw32-g++ -std=c++17 -O2 -static -shared -s IdealLine.cpp \
  -o "$out/IdealLine.asi" -lgdi32 -lxinput1_4 -ladvapi32
```

Only after both commands succeed, copy the new `Lines` folder and
`IdealLine.asi` from the output folder beside the **runtime** executable.
Keep a backup if either name is in use. Launch normally. To uninstall,
close the game and remove only the two items you added. Restoring a backup
also restores the per-country preferences in `Lines/*.enabled`.

The generator opens the local BGX files read-only and creates new files.
Keep the output private. A complete tested installation produced 110 numbered
stage variants, eight shakedowns and eight super specials. Some variants share
the same course. Available stages still depend on game progress.

## Checks

These tests use synthetic data. The last command in the second block optionally
walks each locally generated route at several speeds, including the lap seam.

```sh
rustc --edition 2024 --test generate.rs -o "$out/unit"
"$out/unit"
g++ -std=c++17 -O2 test.cpp -o "$out/check"
"$out/check"
```

```sh
(cd "$out" && set -- && for f in Lines/*.bin; do
  id=${f##*/}
  set -- "$@" "${id%.bin}"
done && ./check "$@")
```

## Design and limits

The Rust generator reads centre markers and terrain triangles, follows a
continuous height through crossings, then minimizes curvature within the road
edges. A backward braking pass and forward acceleration pass account for
slope and cornering load. Each record stores four little-endian floats
(x, y, z and target speed in metres per second) approximately 75 cm apart.
A companion bank file stores two lateral height offsets for the arrow wings.

The 32-bit Direct3D 9 module draws in EndScene, saves and restores device
state and smooths colour transitions. The spaced chevrons are fixed to the
route at roughly 3.75 m intervals. Each uses 15 samples to follow slopes
and camber. The same marker keeps its colour history across the lap seam.
No online times or personal records are required. It uses the stage ID, car position and
camera matrices for this build. It assumes one player and a single viewport.
The public generator computes every route from scratch. It needs more driving
tests, especially at bridges, in bad weather and around super special crossings.
See [runtime notes](../../docs/RUNTIME_NOTES.md) for the difference between
the in-game prototype and the source here.
