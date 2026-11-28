-- Run as a MAME 0.276 autoboot script for ncv2. The TSV output stays local.
local machine = manager.machine
local mcu = machine.devices[":mcu"]
local space = mcu.spaces["program"]
local main = machine.devices[":maincpu"].spaces["program"]
local mode = os.getenv("NCV2_SOUND_PROBE_MODE") or "session"
local output = assert(os.getenv("NCV2_SOUND_PROBE_OUT"))
if mode == "qualify" then
    -- Install a synthetic 68000 program in MAME's private ROM mapping.
    -- MOVE.W #1,$c3ff0a releases the H8; BRA.S loops without touching RAM.
    local entry = main:read_u32(4)
    for i, word in ipairs({0x33fc, 1, 0x00c3, 0xff0a, 0x60fe}) do
        main:write_direct_u16(entry + 2 * (i - 1), word)
    end
    local out = assert(io.open(output, "w"))
    local frame = 0
    local function time()
        return machine.time:as_ticks(16384000)
    end
    local function event(kind, address, data, mask)
        out:write(("%s %d %06x %04x %04x %06x\n"):format(
            kind, time(), address, data & mask, mask, mcu.state["PC"].value))
    end
    local function snapshot(label)
        out:write(("snapshot %s %d\n"):format(label, time()))
        local image = assert(io.open(output .. "." .. label .. ".ram", "wb"))
        image:write(main:read_range(0x400000, 0x40ffff, 8))
        image:close()
    end
    local function poke(offset, value)
        out:write(("input %d %04x %04x\n"):format(time(), offset, value))
        main:write_u16(0x400000 + offset, value)
    end

    snapshot("initial")
    out:write(("ports %04x %04x\n"):format(
        machine.ioport.ports[":DSW"]:read(), machine.ioport.ports[":P1_P2"]:read()))
    local taps = {
        main:install_write_tap(0xc3ff0a, 0xc3ff0b, "release", function(_, data)
            if data ~= 0 then out:write(("release %d\n"):format(time())) end
        end),
        space:install_write_tap(0x200000, 0x20ffff, "RAM", function(a, d, m)
            event("W", a, d, m)
        end),
        space:install_write_tap(0xa00000, 0xa07fff, "C352 output", function(a, d, m)
            event("C", a, d, m)
        end),
        space:install_read_tap(0xa00000, 0xa07fff, "C352 input", function(a, d, m)
            event("R", a, d, m)
        end),
        space:install_write_tap(0xffff68, 0xffff69, "TCNT0", function(a, d, m)
            event("T", a, d, m)
        end),
    }
    _G.sound_frame = emu.add_machine_frame_notifier(function()
        frame = frame + 1
        if frame == 4 then
            snapshot("boot")
            -- Request one IRQ5 input exchange and a byte copy from the
            -- sound ROM header to an otherwise idle shared-RAM buffer.
            poke(0x0000, 1)
            poke(0x0052, 7)
            poke(0x0054, 0)
            poke(0x0056, 0x8000)
            poke(0x0058, 0x0020)
            poke(0x005a, 0x6800)
            poke(0x0050, 0x0100)
        elseif frame == 7 then
            snapshot("irq5")
            poke(0x0580, 0x5a5a)
        elseif frame == 9 then
            assert(main:read_u16(0x400580) == 0, "sound reset was not acknowledged")
            snapshot("reset")
            poke(0x0100, 0x410a)
        elseif frame == 14 then
            snapshot("start")
            machine:exit()
        end
    end)
    _G.sound_stop = emu.add_machine_stop_notifier(function()
        for _, tap in ipairs(taps) do tap:remove() end
        out:close()
    end)
    return
end
assert(mode == "session" or mode == "sweep")

local touches = {}
local starts = {}
local start_events = {}
local banks = {}
local formats = {}
local reset_writes = {}
local sweep = {}
local frame = 0
local ticks = 0
local first_tick, last_tick

-- Tap offsets are aligned bus addresses. The mask identifies which bytes
-- were touched. The PC can already point to the next instruction.
local function observe(kind, address, mask)
    local pc = mcu.state["PC"].value
    local key = (pc << 40) | (address << 16) | mask
    local counts = touches[kind]
    counts[key] = (counts[key] or 0) + 1
    return pc
end

touches.R, touches.W, touches.C = {}, {}, {}
local reads = space:install_read_tap(0x200000, 0x20ffff, "shared read", function(address, _, mask)
    local pc = observe("R", address, mask)
    if address == 0x200580 and pc == 0x124c then
        ticks = ticks + 1
        last_tick = machine.time:as_double()
        first_tick = first_tick or last_tick
    end
end)
local writes = space:install_write_tap(0x200000, 0x20ffff, "shared write", function(address, data, mask)
    local pc = observe("W", address, mask)
    if address >= 0x200100 and address < 0x200140 and pc == 0x1450 then
        local id = data & 0x7ff
        starts[id] = (starts[id] or 0) + 1
        start_events[#start_events + 1] = { frame, machine.time:as_double(), id }
    elseif address == 0x200580 then
        reset_writes[#reset_writes + 1] = { frame, data, mask }
    end
end)
local chip = space:install_write_tap(0xa00000, 0xa07fff, "C352 write", function(address, data, mask)
    observe("C", address, mask)
    if address < 0xa00200 and mask == 0xffff then
        if address % 0x10 == 8 then banks[data] = true end
        if address % 0x10 == 6 and (data & 0x4000) ~= 0 then
            formats[data & 0x3f] = true
        end
    end
end)

if mode == "sweep" then
    -- Command zero is the main CPU's post-reset request. Skip other
    -- entries that resolve to the exact same target as zero.
    local function target(id)
        local offset = 0x800e + 3 * id
        return space:read_u8(offset) | (space:read_u8(offset + 1) << 8)
            | (space:read_u8(offset + 2) << 16)
    end
    local default = target(0)
    for id = 0, 676 do
        if id == 0 or target(id) ~= default then
            local slot = main:read_u8(0x1481e + id)
            assert(slot < 32)
            sweep[#sweep + 1] = { id, 0x400100 + 2 * slot }
        end
    end
end

local pulses = {
    [560] = { ":DSW", "Coin 1" },
    [630] = { ":P1_P2", "1 Player Start" },
    [820] = { ":P1_P2", "1 Player Start" },
    [900] = { ":P1_P2", "P1 Button 1" },
    [1100] = { ":P1_P2", "1 Player Start" },
}
local button
local function play_session()
    local pulse = pulses[frame]
    if pulse then
        button = machine.ioport.ports[pulse[1]].fields[pulse[2]]
        button:set_value(1)
    elseif pulses[frame - 6] then
        button:clear_value()
    end
    if frame == 2200 then machine:exit() end
end

local function sweep_commands()
    -- Give the actual firmware four frames per ID, with a reset immediately
    -- before posting each request. Main CPU and timers keep running.
    local step = frame - 500
    if step < 0 then return end
    local entry = sweep[(step // 4) + 1]
    if not entry then
        machine:exit()
    elseif step % 4 == 0 then
        main:write_u16(0x400580, 0x5a5a)
    elseif step % 4 == 1 then
        assert(main:read_u16(0x400580) == 0, "H8 did not acknowledge reset")
        main:write_u16(entry[2], 0x4000 | entry[1])
    end
end

_G.sound_frame = emu.add_machine_frame_notifier(function()
    frame = frame + 1
    if mode == "session" then play_session() else sweep_commands() end
end)

local function keys(entries)
    local sorted = {}
    for key in pairs(entries) do sorted[#sorted + 1] = key end
    table.sort(sorted)
    return sorted
end

_G.sound_stop = emu.add_machine_stop_notifier(function()
    local out = assert(io.open(output, "w"))
    out:write(("frames\t%d\nticks\t%d\nsweep\t%d\n"):format(frame, ticks, #sweep))
    if ticks > 1 then
        out:write(("tick_span_seconds\t%.9f\n"):format(last_tick - first_tick))
    end
    for _, kind in ipairs({ "R", "W", "C" }) do
        for _, key in ipairs(keys(touches[kind])) do
            out:write(("%s\t%06x\t%06x\t%04x\t%d\n"):format(
                kind, key >> 40, (key >> 16) & 0xffffff, key & 0xffff, touches[kind][key]))
        end
    end
    for _, id in ipairs(keys(starts)) do out:write(("start\t%03x\t%d\n"):format(id, starts[id])) end
    for _, event in ipairs(start_events) do
        out:write(("start_event\t%d\t%.9f\t%03x\n"):format(table.unpack(event)))
    end
    for _, bank in ipairs(keys(banks)) do out:write(("bank\t%04x\n"):format(bank)) end
    for _, flags in ipairs(keys(formats)) do out:write(("format\t%02x\n"):format(flags)) end
    for _, event in ipairs(reset_writes) do
        out:write(("reset\t%d\t%04x\t%04x\n"):format(table.unpack(event)))
    end
    out:close()
    reads:remove()
    writes:remove()
    chip:remove()
end)
