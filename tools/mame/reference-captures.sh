#!/bin/sh
# Regenerate the reference capture sets used by the test suite.
#
#   NCV2_MAME=/path/to/mame NCV2_ROM_DIR=/dir/with/ncv2.zip \
#       tools/mame/reference-captures.sh OUTPUT_DIR
#
# Frame numbers count from power-on with a fresh (empty) NVRAM directory, so
# the results are deterministic.  Captures are ROM-derived: never commit them.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
out=${1:?usage: reference-captures.sh OUTPUT_DIR}

capture() { # name frames inputs
    rm -rf "$out/$1"
    NCV2_CAPTURE_DIR="$out/$1" NCV2_CAPTURE_FRAMES=$2 NCV2_INPUTS=$3 "$here/run.sh"
    rm -rf "$out/$1/.mame"
}

coin_and_select='560-566|:DSW|Coin 1;630-636|:P1_P2|1 Player Start;820-826|:P1_P2|1 Player Start'

# Boot, attract mode, Game Select and Pac-Man Mode Select.
capture attract "$(seq -s, 60 60 1260)" "$coin_and_select"

# Pac-Man Arrangement (two-plane 8-bit mode with colour fetch).
capture arg-1560 1560 "$coin_and_select;900-906|:P1_P2|P1 Button 1;1100-1106|:P1_P2|1 Player Start"
