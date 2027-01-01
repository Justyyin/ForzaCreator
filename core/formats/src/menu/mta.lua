local open, chosen, values, started = false, 1, {}, false
local sw, sh = guiGetScreenSize()
local weather, hour, view, rain, hud = 0, 12, dxGetStatus and getCameraFieldOfView("player") or 70, 0, true

local function box()
    local w, row = sw * design.width, design.row * sh / 1080
    local h = 110 * sh / 1080 + row * #entries
    local x, y = sw * 0.04, (sh - h) / 2
    if design.place == "center" then x = (sw - w) / 2
    elseif design.place == "right" then x = sw * 0.96 - w
    elseif design.place == "bottom" then x, y = (sw - w) / 2, sh * 0.95 - h end
    return x, y, w, h, row
end

local function draw()
    local x, y, w, h, row = box()
    local scale = design.size * sh / 1080
    if design.picture and not started then
        dxDrawImage(0, 0, sw, sh, "background.png")
    else
        dxDrawRectangle(0, 0, sw, sh, tocolor(0, 0, 0, design.dim))
    end
    dxDrawRectangle(x, y, w, h, design.surface)
    dxDrawText(design.title, x + 16, y + 12, x + w - 16, y + 60, design.letters, scale * 1.6, "default-bold", "left", "top", true)
    dxDrawText(design.subtitle, x + 16, y + 62 * sh / 1080, x + w - 16, y + 100, design.letters, scale * 0.8, "default", "left", "top", true)
    local top = y + 100 * sh / 1080
    for i, entry in ipairs(entries) do
        local at = top + (i - 1) * row
        if i == chosen then dxDrawRectangle(x + 8, at, w - 16, row - 4, design.accent) end
        local color = i == chosen and design.on or design.letters
        dxDrawText(entry.text, x + 20, at, x + w - 20, at + row - 4, color, scale, "default-bold", "left", "center", true)
        dxDrawText(values[i] or "", x + 20, at, x + w - 20, at + row - 4, color, scale, "default", "right", "center", true)
    end
end

local function show(on)
    if on == open then return end
    open = on
    showCursor(on)
    if on then addEventHandler("onClientRender", root, draw) else removeEventHandler("onClientRender", root, draw) end
    if not on then started = true end
end

local acts = {
    resume = function() show(false) end,
    weather = function()
        weather = (weather + 1) % 20
        setWeather(weather)
        return "no. " .. weather
    end,
    time = function()
        hour = (getTime() + 1) % 24
        setTime(hour, 0)
        return hour .. ":00"
    end,
    fov = function()
        view = view >= 110 and 60 or view + 5
        setCameraFieldOfView("player", view)
        setCameraFieldOfView("vehicle", view)
        return view .. "°"
    end,
    rain = function()
        rain = rain >= 2 and 0 or rain + 0.25
        setRainLevel(rain)
        return math.floor(rain * 50) .. " %"
    end,
    ["repair"] = function()
        local car = getPedOccupiedVehicle(localPlayer)
        if not car then return "no car" end
        fixVehicle(car)
        return "done"
    end,
    flip = function()
        local car = getPedOccupiedVehicle(localPlayer)
        if not car then return "no car" end
        local _, _, turn = getElementRotation(car)
        setElementRotation(car, 0, 0, turn)
        return "done"
    end,
    hud = function()
        hud = not hud
        setPlayerHudComponentVisible("all", hud)
        return hud and "on" or "off"
    end,
    website = function() return design.website end,
}

local function press(i)
    local act = acts[entries[i].act]
    if act then values[i] = act() end
end

bindKey(design.key, "down", function() show(not open) end)
bindKey("arrow_d", "down", function() if open then chosen = chosen % #entries + 1 end end)
bindKey("arrow_u", "down", function() if open then chosen = (chosen - 2) % #entries + 1 end end)
bindKey("enter", "down", function() if open then press(chosen) end end)

local function under(cx, cy)
    local x, y, w, _, row = box()
    local i = math.floor((cy - y - 100 * sh / 1080) / row) + 1
    if cx > x and cx < x + w and entries[i] then return i end
end

addEventHandler("onClientCursorMove", root, function(_, _, cx, cy)
    if open then chosen = under(cx, cy) or chosen end
end)
addEventHandler("onClientClick", root, function(button, state, cx, cy)
    if not open or button ~= "left" or state ~= "down" then return end
    local i = under(cx, cy)
    if i then press(i) end
end)

-- The first time it is the start menu.
addEventHandler("onClientResourceStart", resourceRoot, function() show(true) end)
addEventHandler("onClientResourceStop", resourceRoot, function()
    setPlayerHudComponentVisible("all", true)
    if open then showCursor(false) end
end)
