#!/usr/bin/env bash
# Subsets the bundled fonts to the characters the app uses (needs fonttools: pip install fonttools).
# Originals live in assets/fonts/original; subsets are written to assets/fonts.
set -euo pipefail
cd "$(dirname "$0")/../assets/fonts"
PYFTSUBSET=${PYFTSUBSET:-pyftsubset}
TEXT="U+0020-007E,U+00A0-024F,U+0300-036F,U+0370-03FF,U+0400-04FF,U+1E00-1EFF,U+2000-206F,U+20A0-20CF,U+2100-214F,U+2190-21FF,U+2212,U+2215,U+2219,U+221E,U+2248,U+2260,U+2264,U+2265,U+25A0-25FF,U+2713,U+2714,U+2717,U+FFFD"
MATH="U+0020-007E,U+00A0-00FF,U+0300-036F,U+0370-03FF,U+2000-206F,U+2100-214F,U+2190-23FF,U+25A0-25FF,U+27C0-27FF,U+2980-2AFF,U+1D49C-1D4CF,U+1D538-1D56B,U+1D7D8-1D7E1"
sub() { "$PYFTSUBSET" "original/$1" --unicodes="$2" --layout-features='*' --output-file="$1"; }
sub IBMPlexSans.ttf "$TEXT"
sub Kalam-Regular.ttf "$TEXT"
sub Kalam-Bold.ttf "$TEXT"
sub JetBrainsMono.ttf "$TEXT,U+2318,U+2325,U+21E7,U+25B6,U+25BE,U+2500-257F"
sub STIXTwoText.ttf "$MATH"
sub STIXTwoText-Italic.ttf "$MATH"
sub NotoSansMath.ttf "$MATH"
# Drop unused variation axes/ranges.
FONTTOOLS=${FONTTOOLS:-fonttools}
"$FONTTOOLS" varLib.instancer IBMPlexSans.ttf wdth=100 wght=400:700 -o IBMPlexSans.ttf -q
"$FONTTOOLS" varLib.instancer JetBrainsMono.ttf wght=400:700 -o JetBrainsMono.ttf -q
ls -l *.ttf
