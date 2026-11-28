#!/usr/bin/env python3
"""Exact 68000 listings of the main program, for reverse engineering.

The program has data mixed with code, so a linear disassembly misaligns.
This tool decodes from each reachable block start instead (recursive
descent over branches, calls and `jmp pc@(table,dn)` switch tables).

Needs a 68000 objdump and the main CPU program as a raw binary (from the
user's ROM set; never committed).  Set:

    NCV2_M68K_OBJDUMP   m68k objdump binary (e.g. m68k-linux-gnu-objdump)
    NCV2_M68K_LIBS      optional LD_LIBRARY_PATH for that objdump
    NCV2_MAINCPU        main CPU program, 1 MiB, byte-swapped to big endian

Commands (addresses in hex):

    flow ENTRY...       listing of each routine, with its calls and tail jumps
    reach ENTRY...      routines and instructions reachable from the entries
    handlers ENTRY...   fixed point over calls and task-handler assignments.
                        Options: --variant original|arrangement, --shell-only, --json
    raw START-END       raw words
    cover FILE ENTRY... listing of each routine marking the instructions
                        listed in FILE (`NCV2_COVERAGE` of the session test):
                        `*` executed, `-` never executed
    callers TARGET...   instructions in reachable code that branch or call
                        TARGET (searches from ENTRY list given by --from)

Caveats: handlers follows reviewed table and continuation idioms. It
reports unresolved indirect transfers and computed handler stores.  objdump prints `d(An,Dn)` displacements
in hex without a prefix (`fp@(24,d0:w)` is fp+0x24) but plain `d(An)` in
decimal (`fp@(24)` is fp+24).
"""

import argparse
from collections import defaultdict
from functools import lru_cache
import json
import os
import re
import subprocess
import sys

OBJ = os.environ.get("NCV2_M68K_OBJDUMP")
LIBS = os.environ.get("NCV2_M68K_LIBS", "")
BIN = os.environ.get("NCV2_MAINCPU")

LINE = re.compile(r"^ +([0-9a-f]+):\t([0-9a-f ]+?)\s*\t(.*)$")
COND = re.compile(r"^(b(hi|ls|cc|cs|ne|eq|vc|vs|pl|mi|ge|lt|gt|le)|db\w+)")
SWITCH = re.compile(r"(jmp|jsr) %pc@\(0x([0-9a-f]+),%d\d:w\)")
_cache = {}


def _block(start):
    out = subprocess.run(
        [OBJ, "--insn-width=16", "-D", "-b", "binary", "-m", "m68k",
         f"--start-address={start:#x}", f"--stop-address={start + 0x310:#x}", BIN],
        capture_output=True, text=True, env={"LD_LIBRARY_PATH": LIBS}, check=True,
    ).stdout
    # The trailing decode margin avoids caching a truncated instruction.
    return [(int(m.group(1), 16), len(m.group(2).replace(" ", "")) // 2,
             m.group(3).strip())
            for m in map(LINE.match, out.splitlines())
            if m and int(m.group(1), 16) < start + 0x300]


def get(address):
    """(text, next address) of the instruction decoded at `address`."""
    if address not in _cache:
        insts = _block(address)
        for a, size, text in insts:
            if a in _cache:
                break
            _cache[a] = text, a + size
            if text.split()[0].startswith(("bra", "jmp", "rts", "rte", "rtr", ".",
                                           "illegal", "stop")):
                break
    return _cache.get(address)


def _target(text):
    m = re.search(r"0x([0-9a-f]+)", text)
    return int(m.group(1), 16) if m else None


# The scheduler supplies A5; the task allocator returns A4. Other
# registers at these sites alias an allocated object or a linked task.
HANDLER_FIELD = re.compile(r"%a[0-5]@\(28\)$")
ALIAS_STORES = {
    0x48a40, 0x4c2e8, 0x4c2fa,
    0x8cef4, 0x935a0, 0x93ca4, 0x93cb0, 0x9472e, 0x94da4,
    0x97a20, 0x97a56, 0x97c9e, 0x97cf2, 0x97d00,
    0xaf6fc, 0xaf764, 0xb719a,
    0xbba26, 0xbba32, 0xbbd54, 0xbd1b6,
    0xc975e, 0xcad9e, 0xcadb6,
}
VARIANT_TEST = "tstw %fp@(192)"
PC_LOAD = re.compile(r"(?:moveal|movel) %pc@\(0x([0-9a-f]+)(?:,%d[0-7]:[wl])?\),(.+)$")
PUSH = re.compile(r"movel #(\d+),%sp@-$")

# Reviewed table accesses keyed by instruction address. Values describe byte
# offsets into the ROM table, with an exclusive upper bound and a stride.
# No scan for plausible-looking pointer values is used.
POINTER_OFFSETS = {
    # Direct-to-task stores. 4e160 masks the index; a7034 is the first
    # instruction immediately after the round table at a6fcc.
    0x4e164: range(0, 16, 4),
    0xa6f8e: range(4, 0xa7034 - 0xa6fcc, 4),
}
# Transfer -> (PC-relative load site, byte offsets). Bounds come from
# masks, the adjacent code/table boundary, or the producer of a state index.
ROM_TRANSFERS = {
    0x8441c: ((0x84412, range(0, 16, 4)),),
    0x84460: ((0x84456, range(0, 16, 4)),),
    0x846ae: ((0x846a8, range(0, 64, 4)),),
    0x8474e: ((0x8474a, range(0, 64, 4)),),
    0x84bc6: ((0x84bc0, range(0, 64, 4)),),
    0x8518c: ((0x85188, range(0, 16, 4)),),
    0x891d2: ((0x891c8, range(0, 16, 4)),),
    0x892b4: ((0x892aa, range(0, 16, 4)),),
    0x89a50: ((0x89a4c, range(0, 48, 4)),),
    0x8a552: ((0x8a54e, range(0, 48, 4)),),
    0x8ae1e: ((0x8ae1a, range(0, 32, 4)),),
    0x8b972: ((0x8b96e, range(0, 16, 4)),),
    0x8ba36: ((0x8ba32, range(0, 64, 4)),),
    0x90490: ((0x9048c, range(0, 16, 4)),),
    0x90dd8: ((0x90dd4, range(0, 64, 4)),),
    0x91010: ((0x9100c, range(0, 128, 4)),),
    0x916d6: ((0x916d2, range(0, 128, 4)),),
    0x92474: ((0x92470, range(0, 28, 4)),),
    0x92b88: ((0x92b84, range(0, 16, 4)),),
    0x92f8a: ((0x92f86, range(0, 20, 4)),),
    0x92fde: ((0x92fda, range(0, 64, 4)),),
    0x93366: ((0x93362, range(0, 16, 4)),),
    0x950aa: ((0x950a6, range(0, 32, 4)),),
    0x9614c: ((0x96148, range(0, 28, 4)),),
    0x96af4: ((0x96af0, range(0, 0xe0, 0x20)),),
    0x978e2: ((0x978de, range(0, 20, 4)),),
    0x9df62: ((0x9df5e, range(0, 20, 4)),),
    0xaf9e4: ((0xaf9e0, range(0, 16, 4)),),
    0xb00d8: ((0xb00d4, range(0, 16, 4)),),
    0xb01aa: ((0xb017e, range(0, 20, 4)), (0xb018e, range(0, 16, 4))),
    0xb1f88: ((0xb1f84, range(0, 32, 4)),),
    0xb33be: ((0xb33ba, range(0, 32, 4)),),
    0xb5daa: ((0xb5da6, range(0, 32, 4)),),
    0xb7210: ((0xb720c, range(0, 16, 4)),),
    0xb7b90: ((0xb7b8c, range(0, 16, 4)),),
    0xbabc0: ((0xbabbc, range(0, 128, 4)),),
}
# Synthetic continuations (push an address, then branch to an RTS routine).
RETURN_JUMPS = {0x8441c, 0x84460, 0x891d2, 0x892b4, 0x975d8}
RETURN_SITES = {0x84416, 0x8445a, 0x891cc, 0x892ae, 0x975d2}
# Reviewed indexed jumps and calls which fetch a signed word displacement before
# dispatch. The ranges are bounded by the adjacent code/data or index mask.
RELATIVE_TRANSFERS = {
    0xbe328: (0xbe310, 8),
    0xbe616: (0xbe61a, 4),
    0xbe83c: (0xbe840, 4),
    0xbe9c6: (0xbe9ca, 4),
    0xbf642: (0xbf64c, 4),
    0xbf736: (0xbf756, 8),
    0xbf7ca: (0xbf7d6, 8),
    0xbfba2: (0xbfbda, 4),
    0xc07aa: (0xc07e2, 4),
    0xc0b26: (0xc0b2a, 3),
    0xc0b34: (0xc0b38, 11),
    0xc0b58: (0xc0b5c, 11),
    0xc0b7c: (0xc0b80, 14),
    0xc0e84: (0xc0eb2, 14),
    0xc0dc4: (0xc0dc8, 4),
    0xc6f78: (0xc6fa4, 8),
    0xc771a: (0xc7772, 5),
    0xc77a4: (0xc77ac, 2),
    0xc77d8: (0xc77e0, 8),
    0xc7818: (0xc781e, 2),
    0xc8ca8: (0xc8cac, 12),
    0xc95ba: (0xc95be, 15),
    0xccfe2: (0xcd010, 14),
    0xcd210: (0xcd218, 4),
    0xcd5c2: (0xcd5cc, 4),
    0xcd8b0: (0xcd8ba, 4),
    0xcdaa6: (0xcdab0, 4),
    0xcdf54: (0xce2b0, 4),
    0xce390: (0xce39a, 4),
    0xce642: (0xce2b0, 4),
    0xce8ac: (0xce2b0, 4),
    0xcf662: (0xcf668, 4),
    0xcfa38: (0xcfa48, 14),
    0xcfe7a: (0xcfe7e, 4),
    0xd01fc: (0xd0200, 6),
    0xdc592: (0xdc5a2, 7),
    0xdc662: (0xdc7ac, 4),
    0xdc796: (0xdc7ac, 4),
    0xdcc5a: (0xdcc60, 4),
    0xdd2ec: (0xdd2f6, 4),
    0xdd42c: (0xdd436, 4),
    0xdd728: (0xdd738, 6),
    0xdd800: (0xdd826, 13),
    0xddf2c: (0xddf3c, 6),
    0xde052: (0xde07e, 13),
    0xde7fa: (0xde80a, 6),
    0xde8d2: (0xde91a, 16),
    0xded58: (0xded62, 13),
    0xdf876: (0xdf886, 7),
    0xdf964: (0xdfabe, 4),
    0xdfaa6: (0xdfabe, 4),
    0xdfbb6: (0xdfbbc, 4),
    0xdfd2e: (0xdfd3e, 13),
    0xe028c: (0xe029c, 7),
    0xe0384: (0xe04ce, 4),
    0xe04b8: (0xe04ce, 4),
    0xe05c6: (0xe05cc, 4),
    0xe091a: (0xe092a, 7),
    0xe09fa: (0xe0b54, 4),
    0xe0b3c: (0xe0b54, 4),
    0xe0c4c: (0xe0c52, 4),
    0xe0d38: (0xe0d48, 13),
    0xe11da: (0xe11ea, 7),
    0xe12ba: (0xe1414, 4),
    0xe13fc: (0xe1414, 4),
    0xe150c: (0xe1512, 4),
    0xe18fc: (0xe190c, 7),
    0xe19be: (0xe1b08, 4),
    0xe1af2: (0xe1b08, 4),
    0xe1c3a: (0xe1c40, 4),
    0xe1ffc: (0xe200c, 4),
    0xe28aa: (0xe28ba, 5),
    0xe2e64: (0xe2e74, 5),
    0xe3e70: (0xe3e8e, 6),
    0xe4804: (0xe4858, 17),
    0xe4bf6: (0xe4c72, 17),
    0xed8ae: (0xed8ee, 4),
    0xed9b0: (0xed9c4, 6),
}
# Records with a word key followed by a long pointer. Include the final
# sentinel because e8164 checks the key before it checks for end of table.
CALL_RECORDS = {
    0x8fab4: (0x8f9c0, range(0, 6 * 8, 8)),
    0xe304e: (0xe305c, range(0, 4 * 6, 6)),
    0xe816a: (0xe817c, range(0, 16 * 6, 6)),
}
SHELL_DISPATCH = {
    0x25922: (0x25928, range(0, 12, 4)),
    0x25b0c: (0x25b14, range(0, 12, 4)),
}
CREDIT_DISPATCH = {
    0x141e4: (0x1464c, range(0, 8, 4)),
    0x14214: (0x1465c, range(0, 8, 4)),
    0x14444: (0x14654, range(0, 8, 4)),
}
# Register-to-task stores whose reaching definitions are ROM LEAs.
HANDLER_LEAS = {
    0xc8c70: (0xc8c3c,),
    0xe5d5e: (0xe5cb0, 0xe5cc0),
    0xe5daa: (0xe5cb0, 0xe5cc0),
}
# d06c6 is fed by the indexed load at d06b0. Its index is shared with
# the six adjacent 50-word arrays beginning at d06ea.
HANDLER_ARRAYS = {
    0x8fab0: (0x8f9c0, range(0, 6 * 8, 8)),
    0xc9778: (0xc97f6, range(0, 5 * 16, 16)),
    0xd0278: (0xd0414, range(0, 0xd0438 - 0xd0414, 4)),
    0xd0310: (0xd0500, range(0, 0xd0510 - 0xd0500, 4)),
    0xd06c6: (0xd0942, range(0, 50 * 4, 4)),
}


@lru_cache(maxsize=1)
def rom():
    with open(BIN, "rb") as f:
        return f.read()


def code_address(address):
    return 0 < address < len(rom()) and address % 2 == 0


def word_at(address):
    return int.from_bytes(rom()[address:address + 2], "big", signed=True)


def long_at(address):
    return int.from_bytes(rom()[address:address + 4], "big")


def pointer_values(site, base, indexed):
    offsets = POINTER_OFFSETS.get(site) if indexed else (0,)
    if offsets is None:
        return ()
    return read_pointers(base, offsets)


def read_pointers(base, offsets):
    return tuple(t for offset in offsets if code_address(t := long_at(base + offset)))


def transfer_pointers(site, operand):
    if site == 0xc7ec4:
        # c7e86 initializes the task script pointer. The script contains
        # a frame number and a signed code displacement in each record.
        base = 0xc7eca
        for address in range(base, 0xc7fb4, 4):
            if not 0 <= word_at(address) < 794:
                break
            yield base + word_at(address + 2)
    if site in RELATIVE_TRANSFERS:
        base, count = RELATIVE_TRANSFERS[site]
        for address in range(base, base + 2 * count, 2):
            yield base + word_at(address)
    if site == 0xe4ff4:
        # Word thresholds with a relative call target in every second word.
        for address in range(0xe5002, 0xe5024, 4):
            yield 0xe5000 + word_at(address)
    for tables in (CALL_RECORDS, SHELL_DISPATCH, CREDIT_DISPATCH):
        if site in tables:
            base, offsets = tables[site]
            yield from read_pointers(base, offsets)
    for load_site, offsets in ROM_TRANSFERS.get(site, ()):
        load = PC_LOAD.fullmatch(get(load_site)[0])
        if load and operand == load[2] + "@":
            yield from read_pointers(int(load[1], 16), offsets)


def handler_values(site, source, load):
    if source.startswith("#"):
        return (int(source[1:]),)
    if load:
        return pointer_values(site, int(load[1], 16), ",%d" in source)
    if site in HANDLER_LEAS:
        return tuple(_target(get(address)[0]) for address in HANDLER_LEAS[site])
    if site == 0xd058c:
        # The reachable caller e2508 gets its index via e247a from five
        # words at e3a44. d0414's code table ends at d0438 (level data).
        return read_pointers(0xd0414, (word_at(a) for a in range(0xe3a44, 0xe3a4e, 2)))
    if site in HANDLER_ARRAYS:
        base, offsets = HANDLER_ARRAYS[site]
        return read_pointers(base, offsets)
    return ()


def printer_return(start, continuation):
    """Recognize the two inline VDP printers with matched stack restores."""
    if not code_address(continuation):
        return False
    restore = {
        "moveml %d0-%d1/%a0-%a3,%sp@-": "jmp 0x841ce",
        "moveml %d0-%d2/%a0-%a3,%sp@-": "jmp 0x84202",
    }.get(get(start)[0] if get(start) else None)
    if not restore:
        return False
    # The stub prepares the VDP registers without touching the stack. Its
    # final JMP enters a printer which restores precisely this MOVEM frame.
    pc = get(start)[1]
    while pc < continuation:
        text, nxt = get(pc)
        if text == restore:
            return nxt <= continuation
        if text.split()[0] not in ("lea", "moveb", "movew", "clrb"):
            break
        if "%sp@" in text:
            break
        pc = nxt
    return False


def variant_branch(previous, op, variant):
    if variant is None or previous != VARIANT_TEST:
        return None
    if op.startswith("beq"):
        return variant == "original"
    if op.startswith("bne"):
        return variant == "arrangement"
    return None


def branch_slots(base):
    """Inline dispatch tables whose entries are same-width BRA instructions."""
    first = get(base)
    if not first or not first[0].startswith("bra"):
        return ()
    stride = first[1] - base
    slots = []
    slot = base
    while code_address(slot):
        decoded = get(slot)
        if not decoded or not decoded[0].startswith("bra") or decoded[1] - slot != stride:
            break
        slots.append(slot)
        slot += stride
    return slots


def scan(entry, variant=None, tasks=False, shell_only=False):
    """Follow local branches; record calls, tail jumps and task installs."""
    seen, work, calls, tails = {}, [(entry, None)], set(), set()
    visited, indirect, installs = set(), set(), defaultdict(set)
    while work:
        a, previous = work.pop()
        while a is not None and (a, previous) not in visited and code_address(a):
            visited.add((a, previous))
            got = get(a)
            if not got:
                break
            text, nxt = got
            op = text.split()[0]
            if op.startswith("."):
                indirect.add((a, "undecoded instruction"))
                break
            seen[a] = text
            if op in ("rts", "rte", "rtr", "illegal", "stop"):
                break

            load = PC_LOAD.fullmatch(text)
            if tasks and op == "movel":
                source, _, dest = text[6:].rpartition(",")
                if HANDLER_FIELD.fullmatch(dest):
                    if dest[2] not in "45" and a not in ALIAS_STORES:
                        indirect.add((a, "unproved task pointer for +28 store"))
                        a, previous = nxt, text
                        continue
                    values = handler_values(a, source, load)
                    for target in values:
                        if code_address(target):
                            installs[target].add(a)
                    if not values:
                        indirect.add((a, "computed handler store"))

            if tasks and (push := PUSH.fullmatch(text)):
                continuation = int(push[1])
                if a in RETURN_SITES or printer_return(nxt, continuation):
                    work.append((continuation, None))

            if op.startswith(("jsr", "bsr", "jmp")):
                m = SWITCH.fullmatch(text)
                if m and not (tasks and (a in RELATIVE_TRANSFERS or a == 0xc7ec4)):
                    targets = branch_slots(int(m[2], 16))
                    if m[1] == "jsr":
                        calls.update(targets)
                    else:
                        for slot in targets:
                            seen[slot] = get(slot)[0]
                            work.append((_target(seen[slot]), None))
                    if not targets:
                        indirect.add((a, "unresolved PC-indexed transfer"))
                    if m[1] == "jmp":
                        break
                    previous, a = None, nxt
                    continue
                t = _target(text)
                operand = text.split(maxsplit=1)[1]
                if shell_only and a in SHELL_DISPATCH:
                    previous, a = None, nxt
                    continue
                if t is not None and (operand.startswith("0x") or
                                      re.fullmatch(r"%pc@\(0x[0-9a-f]+\)", operand)):
                    targets = (t,)
                else:
                    targets = ()
                    if tasks:
                        targets = tuple(transfer_pointers(a, operand))
                    prev_load = PC_LOAD.fullmatch(previous or "")
                    if tasks and not targets and prev_load and operand == prev_load[2] + "@":
                        targets = pointer_values(a, int(prev_load[1], 16),
                                                 ",%d" in previous)
                    if not targets:
                        indirect.add((a, "indirect transfer"))
                if op.startswith("jmp"):
                    if a in RETURN_JUMPS:
                        calls.update(targets)
                    elif t is not None and a not in RELATIVE_TRANSFERS:
                        tails.update(targets)
                    else:
                        work.extend((target, None) for target in targets)
                    break
                calls.update(targets)
            elif op.startswith("bra"):
                a, previous = _target(text), None
                continue
            elif COND.match(op) and _target(text) is not None:
                taken = variant_branch(previous, op, variant)
                if taken is not False:
                    work.append((_target(text), None))
                if taken is True:
                    break
            previous = text if op.startswith(("tst", "move")) else None
            a = nxt
    return seen, calls, tails, indirect, installs


def routine(entry):
    """Instructions, calls, tails and unresolved transfers of one routine."""
    seen, calls, tails, indirect, _ = scan(entry)
    return seen, calls, tails, sorted((a, seen.get(a, reason)) for a, reason in indirect)


def reachable(entries):
    done, work, indirect = {}, list(entries), []
    while work:
        e = work.pop()
        if e in done:
            continue
        seen, calls, tails, ind = routine(e)
        done[e] = seen
        indirect += ind
        work += [x for x in calls | tails if x not in done]
    return done, indirect


def handler_closure(entries, variant=None, shell_only=False):
    """Iterate reachable calls, tails and installed handlers to a fixed point."""
    done, installs, unresolved, work = {}, defaultdict(set), set(), list(entries)
    edges = defaultdict(set)
    while work:
        entry = work.pop()
        if entry in done:
            continue
        seen, calls, tails, indirect, writes = scan(entry, variant, tasks=True, shell_only=shell_only)
        if not seen:
            unresolved.add((entry, "invalid entry"))
        done[entry] = seen
        unresolved.update(indirect)
        for target, sites in writes.items():
            installs[target].update(sites)
        targets = calls | tails | writes.keys()
        for target in targets:
            edges[target].add(entry)
        work.extend(sorted(targets - done.keys(), reverse=True))
    return done, installs, sorted(unresolved), edges


def cmd_handlers(args):
    parser = argparse.ArgumentParser(prog="m68k.py handlers")
    parser.add_argument("entries", nargs="+", type=lambda address: int(address, 16))
    parser.add_argument("--variant", choices=("original", "arrangement"),
                        help="specialize adjacent TST.W / BEQ or BNE on the game flag")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--shell-only", action="store_true",
                        help="stop following the sequencer calls into game entries")
    opts = parser.parse_args(args)
    if opts.shell_only and opts.variant:
        parser.error("the shell changes the variant flag")
    done, installs, unresolved, _ = handler_closure(opts.entries, opts.variant,
                                                   shell_only=opts.shell_only)
    starts = {a for seen in done.values() for a in seen}
    bands = defaultdict(int)
    for address in starts:
        bands[f"{address & ~0xffff:05x}"] += 1
    result = dict(routines=len(done), instructions=len(starts),
                  bands=dict(sorted(bands.items())), handlers=sorted(installs),
                  sites={f"{h:x}": sorted(sites) for h, sites in sorted(installs.items())},
                  routines_list=sorted(done), unresolved=unresolved)
    if opts.json:
        print(json.dumps(result))
        return
    print(f"{len(done)} routines, {len(starts)} instructions, {len(installs)} handlers")
    print("Instructions by 64 KiB region:", result["bands"])
    for handler, sites in sorted(installs.items()):
        print(f"  {handler:06x}  set at {' '.join(f'{a:x}' for a in sorted(sites))}")
    for address, reason in unresolved:
        print(f"  {address:06x}  {reason}: {get(address)[0] if get(address) else ""}")


def cmd_flow(args):
    for e in args:
        entry = int(e, 16)
        seen, calls, tails, indirect = routine(entry)
        print(f"=== {entry:x}: {len(seen)} instructions; "
              f"calls {' '.join(f'{c:x}' for c in sorted(calls))}; "
              f"tails {' '.join(f'{t:x}' for t in sorted(tails))}")
        prev = None
        for a in sorted(seen):
            if prev is not None and get(prev) and get(prev)[1] != a:
                print("  ...")
            print(f"  {a:6x}: {seen[a]}")
            prev = a
        for a, text in indirect:
            print(f"  indirect at {a:x}: {text}")


def cmd_cover(args):
    with open(args[0]) as f:
        covered = {int(line, 16) for line in f if line.strip()}
    for e in args[1:]:
        entry = int(e, 16)
        done, _ = reachable([entry])
        seen = {}
        for part in done.values():
            seen.update(part)
        hit = sum(1 for a in seen if a in covered)
        print(f"=== {entry:x} and its callees: {hit}/{len(seen)} instructions executed")
        prev = None
        for a in sorted(seen):
            if prev is not None and get(prev) and get(prev)[1] != a:
                print("  ...")
            print(f"{'*' if a in covered else '-'} {a:6x}: {seen[a]}")
            prev = a


def cmd_reach(args):
    done, indirect = reachable(int(e, 16) for e in args)
    union = set()
    for seen in done.values():
        union |= set(seen)
    print(f"{len(done)} routines, {len(union)} unique instructions")
    bands = {}
    for a in union:
        bands[a >> 16] = bands.get(a >> 16, 0) + 1
    print("by 64 KiB band:", {f"{k:x}0000": v for k, v in sorted(bands.items())})
    print("routines:", " ".join(f"{e:x}" for e in sorted(done)))
    print(f"indirect transfers: {len(indirect)}")
    for a, text in sorted(set(indirect)):
        print(f"  {a:x}: {text}")


def cmd_raw(args):
    start, end = (int(x, 16) for x in args[0].split("-"))
    with open(BIN, "rb") as f:
        f.seek(start)
        data = f.read(end - start)
    for i in range(0, len(data), 16):
        chunk = data[i:i + 16]
        print(f"{start + i:06x}: " + " ".join(chunk[j:j + 2].hex() for j in range(0, len(chunk), 2)))


def cmd_callers(args):
    if "--from" not in args:
        sys.exit("callers TARGET... --from ENTRY...")
    split = args.index("--from")
    targets = {int(t, 16) for t in args[:split]}
    done, _ = reachable(int(e, 16) for e in args[split + 1:])
    for entry, seen in sorted(done.items()):
        for a, text in sorted(seen.items()):
            if _target(text) in targets:
                print(f"{a:6x} (in {entry:x}): {text}")


def main():
    if not OBJ or not BIN:
        sys.exit("set NCV2_M68K_OBJDUMP and NCV2_MAINCPU (see the module docs)")
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    command = {"flow": cmd_flow, "reach": cmd_reach, "raw": cmd_raw,
               "callers": cmd_callers, "cover": cmd_cover,
               "handlers": cmd_handlers}.get(sys.argv[1])
    if not command:
        sys.exit(__doc__)
    command(sys.argv[2:])


if __name__ == "__main__":
    main()
