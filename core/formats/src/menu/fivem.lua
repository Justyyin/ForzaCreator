
local WEATHERS = { "EXTRASUNNY", "CLEAR", "CLOUDS", "OVERCAST", "RAIN", "THUNDER", "FOGGY", "SMOG", "CLEARING", "SNOWLIGHT", "XMAS", "BLIZZARD", "HALLOWEEN" }
local open, hud, weather, fov, rain, snow, traffic = false, true, 0, 0, -1, 0, 10
local hour, camera

-- Colors and title of the pause menu of the game
CreateThread(function()
    ReplaceHudColourWithRgba(116, ACCENT[1], ACCENT[2], ACCENT[3], 255)
    ReplaceHudColourWithRgba(142, ACCENT[1], ACCENT[2], ACCENT[3], 255)
    ReplaceHudColourWithRgba(117, SURFACE[1], SURFACE[2], SURFACE[3], SURFACE[4])
    AddTextEntry("FE_THDR_GTAO", TITLE)
end)

local function show(on)
    open = on
    SetNuiFocus(on, on)
    SendNUIMessage({ open = on })
end

local function within(v, low, high)
    return math.max(low, math.min(high, v))
end

-- The view of the game cannot be made wider by itself, so a camera follows it.
CreateThread(function()
    while true do
        if fov ~= 0 and not IsPauseMenuActive() then
            if not camera then
                camera = CreateCam("DEFAULT_SCRIPTED_CAMERA", true)
                RenderScriptCams(true, true, 300, true, true)
            end
            local at, turn = GetGameplayCamCoord(), GetGameplayCamRot(2)
            SetCamCoord(camera, at.x, at.y, at.z)
            SetCamRot(camera, turn.x, turn.y, turn.z, 2)
            SetCamFov(camera, within(GetGameplayCamFov() + fov, 20.0, 110.0))
            Wait(0)
        else
            if camera then
                RenderScriptCams(false, true, 300, true, true)
                DestroyCam(camera, false)
                camera = nil
            end
            Wait(200)
        end
    end
end)

CreateThread(function()
    while true do
        if traffic ~= 10 then
            local share = traffic / 10.0
            SetVehicleDensityMultiplierThisFrame(share)
            SetRandomVehicleDensityMultiplierThisFrame(share)
            SetParkedVehicleDensityMultiplierThisFrame(share)
            SetPedDensityMultiplierThisFrame(share)
            SetScenarioPedDensityMultiplierThisFrame(share, share)
        end
        if not hud then HideHudAndRadarThisFrame() end
        Wait((traffic ~= 10 or not hud) and 0 or 300)
    end
end)

-- The server sets weather and time again and again, so what is chosen here is held.
CreateThread(function()
    while true do
        Wait(1000)
        if weather > 0 then SetWeatherTypeNowPersist(WEATHERS[weather]) end
        if rain >= 0 then SetRainLevel(rain / 10.0) end
        if snow > 0 then SetSnowLevel(snow / 10.0) end
        if hour then NetworkOverrideClockTime(hour, 0, 0) end
    end
end)

local acts = {
    resume = function() show(false) end,
    game = function()
        show(false)
        ActivateFrontendMenu(GetHashKey("FE_MENU_VERSION_MP_PAUSE"), false, -1)
    end,
    weather = function(step)
        weather = (weather - 1 + step) % #WEATHERS + 1
        ClearWeatherTypePersist()
        SetWeatherTypeNowPersist(WEATHERS[weather])
        return WEATHERS[weather]:lower()
    end,
    time = function(step)
        hour = ((hour or GetClockHours()) + step) % 24
        NetworkOverrideClockTime(hour, 0, 0)
        return hour .. ":00"
    end,
    fov = function(step)
        fov = within(fov + step * 5, -25, 45)
        return (fov > 0 and "+" or "") .. fov
    end,
    rain = function(step)
        rain = within((rain < 0 and 0 or rain) + step, 0, 10)
        SetRainLevel(rain / 10.0)
        return (rain * 10) .. " %"
    end,
    snow = function(step)
        snow = within(snow + step, 0, 10)
        SetSnowLevel(snow / 10.0)
        return (snow * 10) .. " %"
    end,
    traffic = function(step)
        traffic = within(traffic + step, 0, 10)
        return (traffic * 10) .. " %"
    end,
    repair = function()
        local car = GetVehiclePedIsIn(PlayerPedId(), false)
        if car == 0 then return "no car" end
        SetVehicleFixed(car)
        SetVehicleDirtLevel(car, 0.0)
        return "done"
    end,
    flip = function()
        local car = GetVehiclePedIsIn(PlayerPedId(), false)
        if car == 0 then return "no car" end
        SetVehicleOnGroundProperly(car)
        return "done"
    end,
    hud = function()
        hud = not hud
        return hud and "on" or "off"
    end,
    website = function() return WEBSITE end,
    quit = function()
        show(false)
        TriggerServerEvent("ownmenu:leave")
    end,
}

RegisterNUICallback("act", function(data, answer)
    local act = acts[data.act]
    answer({ value = act and act(data.step or 1) or nil })
end)

RegisterCommand("+ownmenu", function() if not IsPauseMenuActive() then show(not open) end end, false)
RegisterCommand("-ownmenu", function() end, false)
RegisterKeyMapping("+ownmenu", "Open the menu", "keyboard", KEY)
