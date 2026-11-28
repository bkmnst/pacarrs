#!/usr/bin/env python3
"""Replay sample-indexed beats through an external MAME 0.276 c352.cpp.

The stand-ins supply ROM bytes and exact-sized output buffers. The device
performs register access, key execution, sample generation and all four mixes.
"""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile


DEVICE_HOST = """
#pragma once
#include <array>
#include <cstdint>
#include <cstring>
#include <vector>
using u8 = uint8_t;
using s8 = int8_t;
using u16 = uint16_t;
using s16 = int16_t;
using u32 = uint32_t;
using s32 = int32_t;
using offs_t = u32;

struct machine_config {};
class device_t {
public:
    device_t(const machine_config &, const char *, const char *, device_t *, u32 rate)
        : rate(rate) {}
    virtual ~device_t() = default;
    u32 clock() const { return rate; }
    template<typename... T> void save_item(T&&...) {}
    template<typename... T> void logerror(T&&...) {}
protected:
    virtual void device_start() {}
    virtual void device_reset() {}
    virtual void device_clock_changed() {}
private:
    u32 rate;
};

struct sound_stream {
    void update() {}
    void set_sample_rate(u32) {}
};
struct read_stream_view {};
struct write_stream_view {
    std::vector<s16> data;
    int samples() const { return static_cast<int>(data.size()); }
    void put_int(int index, int value, int) { data[index] = static_cast<s16>(value); }
};
class device_sound_interface {
public:
    device_sound_interface(const machine_config &, device_t &) {}
protected:
    virtual void sound_stream_update(sound_stream &, const std::vector<read_stream_view> &,
        std::vector<write_stream_view> &) {}
    sound_stream *stream_alloc(int, int, u32) { return &stream; }
private:
    sound_stream stream;
};
template<int Bits> class device_rom_interface {
public:
    device_rom_interface(const machine_config &, device_t &) {}
    std::vector<u8> rom;
protected:
    virtual void rom_bank_pre_change() {}
    u8 read_byte(u32 address) const { return rom[address & (rom.size() - 1)]; }
};

#define ATTR_COLD
#define DECLARE_DEVICE_TYPE(...)
#define DEFINE_DEVICE_TYPE(type, device, name, ...) constexpr auto type = name;
#define NAME(value) value
#define STRUCT_MEMBER(value, member) value
#define COMBINE_DATA(target) (*(target) = (*(target) & ~mem_mask) | (data & mem_mask))
"""

REPLAY = """
#include <algorithm>
#include <cstddef>
#include <fstream>
#include <iostream>
#include <iterator>
#include "c352.cpp"

struct ReplayDevice : c352_device {
    ReplayDevice() : c352_device(machine_config{}, "replay", nullptr, 24576000, 288) {}
    using c352_device::device_start;
    using c352_device::device_reset;
    using c352_device::sound_stream_update;
};

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    ReplayDevice chip;
    std::ifstream rom(argv[1], std::ios::binary);
    chip.rom.assign(std::istreambuf_iterator<char>(rom), {});
    if (chip.rom.empty() || (chip.rom.size() & (chip.rom.size() - 1))) return 2;
    chip.device_start();
    chip.device_reset();

    sound_stream timer;
    std::vector<write_stream_view> outputs(4);
    unsigned long long cursor = 0;
    char mode;
    unsigned long long sample;
    unsigned offset, data, mask;
    while (std::cin >> mode >> sample >> offset >> data >> mask) {
        if (sample < cursor) return 2;
        while (cursor < sample) {
            auto count = std::min(4096ULL, sample - cursor);
            for (auto &output : outputs) output.data.resize(count);
            chip.sound_stream_update(timer, {}, outputs);
            for (unsigned i = 0; i < count; ++i) {
                for (const auto &output : outputs) {
                    auto value = static_cast<u16>(output.data[i]);
                    std::cout.put(static_cast<char>(value));
                    std::cout.put(static_cast<char>(value >> 8));
                }
            }
            cursor += count;
        }
        if (mode == 'W') chip.write(offset / 2, data, mask);
        else if (mode == 'R' && (chip.read(offset / 2) & mask) != data) {
            std::cerr << "read mismatch at sample " << sample << ", offset " << offset
                      << ": expected " << data << ", got " << (chip.read(offset / 2) & mask) << "\\n";
            return 1;
        } else if (mode != 'R' && mode != 'E') return 2;
    }
}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mame_source", type=Path)
    parser.add_argument("replay_dir", type=Path)
    parser.add_argument("--rom", type=Path, default=os.environ.get("NCV2_ROM_PATH"))
    args = parser.parse_args()
    if args.rom is None:
        parser.error("supply the World ROM with --rom or NCV2_ROM_PATH")
    rom_path = args.rom / "ncv2.zip" if args.rom.is_dir() else args.rom
    source = args.mame_source.resolve() / "src/devices/sound"
    with tempfile.TemporaryDirectory(prefix="c352-reference-") as tmp:
        build = Path(tmp)
        (build / "emu.h").write_text(DEVICE_HOST)
        for header in ("dirom.h", "wavwrite.h", "logmacro.h"):
            (build / header).touch()
        (build / "replay.cpp").write_text(REPLAY)
        runner = build / "replay"
        samples = build / "samples.bin"
        with zipfile.ZipFile(rom_path) as rom:
            samples.write_bytes(rom.read("ncs1voic.7c"))
        subprocess.run(
            [os.environ.get("CXX", "c++"), "-std=c++17", "-O2", "-I", tmp, "-I", source,
             build / "replay.cpp", "-o", runner],
            check=True,
        )
        for name in ("timed", "tick", "chip-branches"):
            sample_file = args.replay_dir / "chip-branches.bin" if name == "chip-branches" else samples
            with (args.replay_dir / f"{name}.tsv").open("rb") as events:
                result = subprocess.run(
                    [runner, sample_file],
                    stdin=events, stdout=subprocess.PIPE, check=True,
                )
            expected = (args.replay_dir / f"{name}.pcm").read_bytes()
            if result.stdout != expected:
                mismatch = next(
                    (i for i, pair in enumerate(zip(result.stdout, expected)) if pair[0] != pair[1]),
                    min(len(result.stdout), len(expected)),
                )
                raise SystemExit(f"{name}: first difference at frame {mismatch // 8}, "
                                 f"channel {mismatch // 2 % 4}")
            print(f"{name}: {len(expected) // 8} four-channel frames identical")


if __name__ == "__main__":
    main()
