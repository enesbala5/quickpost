-- Hyprland Lua config. Include with: dofile("/absolute/path/to/examples/hyprland.lua")
-- On NixOS, use the checkout's absolute scripts/quickpost path in the binding.
hl.bind("SUPER + SHIFT + T", hl.dsp.exec_cmd("quickpost toggle"))

local function visible_composer()
    local popup = hl.get_window("class:^quickpost$")
    if popup and popup.visible and popup.workspace
        and popup.workspace.name ~= "special:quickpost-hidden" then
        return popup
    end
end

local function dismiss(popup)
    -- Request a normal close so Quickpost saves before hiding.
    hl.dispatch(hl.dsp.window.close({ window = "address:" .. popup.address }))
end

-- Let the focused composer handle Esc itself (e.g. to exit a panel).
-- If unfocused, close it without swallowing Esc in the focused app.
hl.bind("Escape", function()
    local popup = visible_composer()
    if popup and not popup.active then
        dismiss(popup)
    end
end, { non_consuming = true, submap_universal = true })

-- Observe clicks in the compositor: a normal Wayland window only receives
-- pointer events on its own surface. Leave the click available to its target.
local function dismiss_on_outside_click()
    local popup = visible_composer()
    if not popup then
        return
    end

    local cursor = hl.get_cursor_pos()
    if not cursor then
        return
    end
    local at, size = popup.at, popup.size
    if cursor.x < at.x or cursor.x >= at.x + size.x
        or cursor.y < at.y or cursor.y >= at.y + size.y then
        dismiss(popup)
    end
end

for _, button in ipairs({ 272, 273, 274 }) do -- left, right, middle
    hl.bind("mouse:" .. button, dismiss_on_outside_click, {
        click = true,
        non_consuming = true,
        ignore_mods = true,
    })
end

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
