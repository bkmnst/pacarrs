-- ncv2-rs reference capture script for MAME's `ncv2` driver.
--
-- Drives the original cabinet inputs from a scripted timeline and dumps the
-- complete YGV608 display state, shared RAM, and a MAME screenshot at chosen
-- frames.  The output format ("reversenamco-ygv608-capture-v1") is read by
-- `ncv2_graphics::capture`.  Captures are derived from the ROM and must not be
-- committed.
--
-- Environment:
--   NCV2_CAPTURE_DIR     output directory (created by the caller)
--   NCV2_CAPTURE_FRAMES  comma-separated frame numbers to capture
--   NCV2_INPUTS          semicolon-separated "first-last|PORT|Field Name"
--                        entries; the field is held for frames first..last
--   NCV2_EXIT_FRAME      frame at which MAME exits (default: last capture + 2)
--   NCV2_SNAPSHOT_ONLY   if set, only screenshots are written
--   NCV2_TRACE           optional "first-last:FILE": write a 68000 instruction
--                        trace for frames first..last (needs MAME's -debug
--                        -debugger none options, passed through run.sh)

local out_dir = assert(os.getenv("NCV2_CAPTURE_DIR"), "NCV2_CAPTURE_DIR is not set")
local snapshot_only = os.getenv("NCV2_SNAPSHOT_ONLY") ~= nil

local capture_frames = {}
local last_capture = 0
for token in string.gmatch(os.getenv("NCV2_CAPTURE_FRAMES") or "", "[^,]+") do
    local frame = assert(tonumber(token), "bad frame " .. token)
    capture_frames[frame] = true
    if frame > last_capture then last_capture = frame end
end
local exit_frame = tonumber(os.getenv("NCV2_EXIT_FRAME") or "") or (last_capture + 2)

local inputs = {}
for entry in string.gmatch(os.getenv("NCV2_INPUTS") or "", "[^;]+") do
    local first, last, port, name = string.match(entry, "^(%d+)-(%d+)|([^|]+)|(.+)$")
    assert(first, "bad input entry " .. entry)
    local field = assert(manager.machine.ioport.ports[port], "no port " .. port).fields[name]
    assert(field, "no field " .. name .. " on " .. port)
    table.insert(inputs, { first = tonumber(first), last = tonumber(last), field = field })
end

local trace_first, trace_last, trace_file = string.match(os.getenv("NCV2_TRACE") or "", "^(%d+)-(%d+):(.+)$")
trace_first, trace_last = tonumber(trace_first), tonumber(trace_last)
if trace_first and trace_last + 2 > exit_frame then exit_frame = trace_last + 2 end

local function write_binary(path, data)
    local output = assert(io.open(path, "wb"))
    assert(output:write(data))
    output:close()
end

local function saved_item(device, name)
    local entry = assert(device.items[name], "missing save item " .. name)
    return emu.item(entry)
end

local scalar_names = {
    "0/m_namcond1_gfxbank",
    "0/m_bits16", "0/m_page_x", "0/m_page_y", "0/m_pny_shift",
    "0/m_na8_mask", "0/m_col_shift", "0/m_base_y_shift",
    "0/m_sprite_bank", "0/m_mosaic_aplane", "0/m_mosaic_bplane",
    "0/m_sprite_disable", "0/m_sprite_aux_mode", "0/m_sprite_aux_reg",
    "0/m_border_color", "0/m_dspe", "0/m_md", "0/m_zron", "0/m_flip",
    "0/m_page_size", "0/m_h_display_size", "0/m_v_display_size",
    "0/m_roz_wrap_disable", "0/m_scroll_wrap_disable", "0/m_pattern_size",
    "0/m_h_div_size", "0/m_v_div_size", "0/m_planeA_trans_enable",
    "0/m_planeB_trans_enable", "0/m_priority_mode", "0/m_planeA_color_fetch",
    "0/m_planeB_color_fetch", "0/m_sprite_color_fetch",
    "0/m_crtc.htotal", "0/m_crtc.vtotal", "0/m_crtc.display_hstart",
    "0/m_crtc.display_vstart", "0/m_crtc.display_width",
    "0/m_crtc.display_height", "0/m_crtc.border_width", "0/m_crtc.border_height",
    "0/m_ax", "0/m_dx", "0/m_dxy", "0/m_ay", "0/m_dy", "0/m_dyx",
}

local function capture(frame_number)
    local screen = manager.machine.screens[":screen"]
    local dir = string.format("%s/frame-%05d", out_dir, frame_number)
    os.execute("mkdir -p '" .. dir .. "'")
    assert(screen:snapshot(dir .. "/mame-reference.png") == nil, "snapshot failed")
    if snapshot_only then return end

    local video = manager.machine.devices[":ygv608"]
    local maincpu = manager.machine.devices[":maincpu"]
    write_binary(dir .. "/shared-ram.bin", maincpu.spaces["program"]:read_range(0x400000, 0x40ffff, 8))
    write_binary(dir .. "/pattern-name-table.bin", saved_item(video, "0/m_pattern_name_table"):read_block(0, 4096))
    write_binary(dir .. "/sprite-attribute-table.bin", saved_item(video, "0/m_sprite_attribute_table.b"):read_block(0, 256))
    write_binary(dir .. "/scroll-data-table.bin", saved_item(video, "0/m_scroll_data_table"):read_block(0, 512))
    write_binary(dir .. "/colour-palette.bin", saved_item(video, "0/m_colour_palette"):read_block(0, 768))

    local manifest = assert(io.open(dir .. "/video-state.txt", "w"))
    manifest:write("format=reversenamco-ygv608-capture-v1\n")
    manifest:write(string.format("frame=%d\n", frame_number))
    manifest:write(string.format("maincpu_pc=0x%x\n", maincpu.state["PC"].value))
    manifest:write(string.format("screen_width=%d\n", screen.width))
    manifest:write(string.format("screen_height=%d\n", screen.height))
    for _, name in ipairs(scalar_names) do
        manifest:write(string.format("%s=%s\n", name:sub(3), tostring(saved_item(video, name):read(0))))
    end
    local base_addr = saved_item(video, "0/m_base_addr")
    for index = 0, 15 do
        manifest:write(string.format("m_base_addr[%d]=%s\n", index, tostring(base_addr:read(index))))
    end
    manifest:close()
end

local frame_number = 0
_G.ncv2_capture_notifier = emu.add_machine_frame_notifier(function()
    frame_number = frame_number + 1
    for _, input in ipairs(inputs) do
        if frame_number == input.first then
            input.field:set_value(1)
        elseif frame_number == input.last + 1 then
            input.field:clear_value()
        end
    end
    if capture_frames[frame_number] then
        capture(frame_number)
    end
    if trace_first and frame_number == trace_first then
        local debugger = assert(manager.machine.debugger, "tracing needs -debug -debugger none")
        debugger:command("trace " .. trace_file .. ",:maincpu,noloop")
    elseif trace_first and frame_number == trace_last + 1 then
        manager.machine.debugger:command("trace off,:maincpu")
    end
    if frame_number >= exit_frame then
        manager.machine:exit()
    end
end)
