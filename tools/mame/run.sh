#!/bin/sh
# Run MAME headless against a user-supplied ROM directory with capture.lua.
# Usage: NCV2_MAME=/path/to/mame NCV2_ROM_DIR=/dir/with/ncv2.zip \
#        NCV2_CAPTURE_DIR=... NCV2_CAPTURE_FRAMES=... tools/mame/run.sh [extra MAME args]
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
mame=${NCV2_MAME:-mame}
: "${NCV2_ROM_DIR:?set NCV2_ROM_DIR to the directory holding ncv2.zip}"
: "${NCV2_CAPTURE_DIR:?set NCV2_CAPTURE_DIR}"
mkdir -p "$NCV2_CAPTURE_DIR"
NCV2_CAPTURE_DIR=$(CDPATH= cd -- "$NCV2_CAPTURE_DIR" && pwd); export NCV2_CAPTURE_DIR
home=${NCV2_MAME_HOME:-$NCV2_CAPTURE_DIR/.mame}
mkdir -p "$NCV2_CAPTURE_DIR" "$home/cfg" "$home/nvram" "$home/snap"
export SDL_VIDEODRIVER="${SDL_VIDEODRIVER-dummy}" SDL_AUDIODRIVER="${SDL_AUDIODRIVER-dummy}"
# A fresh, empty nvram directory gives every capture the same cold-boot state.
exec "$mame" -rompath "$NCV2_ROM_DIR" -homepath "$home" -cfg_directory "$home/cfg" \
    -nvram_directory "$home/nvram" -snapshot_directory "$home/snap" \
    -video none -sound none -nothrottle -skip_gameinfo -seconds_to_run 600 \
    -autoboot_script "$here/capture.lua" "$@" ncv2
