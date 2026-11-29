#!/bin/sh
# Developer-only regeneration. Normal builds use the checked-in SPIR-V.
set -eu
cd "$(dirname "$0")/.."
glslangValidator -V crates/ncv2-sdl3/shaders/crt.frag -o crates/ncv2-sdl3/shaders/crt.spv
spirv-val crates/ncv2-sdl3/shaders/crt.spv
