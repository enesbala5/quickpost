-- Hyprland Lua config. Include with: dofile("/absolute/path/to/examples/hyprland.lua")
-- On NixOS, use the checkout's absolute scripts/quickpost path in the binding.
hl.bind("SUPER + SHIFT + T", hl.dsp.exec_cmd("quickpost toggle"))

-- Vicinae-inspired rules for a regular window, not a layer-shell surface.
-- Quickpost paints the 85% alpha surface itself; enable global blur to blur behind it.
hl.window_rule({
    name = "quickpost-composer",
    match = { class = "^quickpost$" },
    float = true,
    pin = true,
    size = { "520", "200" },
    move = { "((monitor_w - 520) / 2)", "(monitor_h - 240)" },
    no_initial_focus = false,
    border_size = 0,
    rounding = 0,
    no_shadow = true,
    no_blur = false,
    no_anim = true,
})
