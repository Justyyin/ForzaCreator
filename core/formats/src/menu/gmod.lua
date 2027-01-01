
local function fonts()
    surface.CreateFont("OwnMenuTitle", { font = "Roboto", size = ScreenScaleH and math.Round(SIZE * 1.7 * ScrH() / 1080) or 32, weight = 700 })
    surface.CreateFont("OwnMenuText", { font = "Roboto", size = math.Round(SIZE * ScrH() / 1080), weight = 500 })
end
fonts()
hook.Add("OnScreenSizeChanged", "OwnMenu", fonts)

local menu
local wide = 0

local acts = {
    resume = function() menu:Remove() end,
    game = function()
        menu:Remove()
        gui.ActivateGameUI()
    end,
    fov = function(button)
        wide = wide >= 40 and -20 or wide + 10
        button.value = (wide > 0 and "+" or "") .. wide
    end,
    hud = function(button)
        local on = GetConVar("cl_drawhud"):GetBool()
        RunConsoleCommand("cl_drawhud", on and "0" or "1")
        button.value = on and "off" or "on"
    end,
    website = function() if WEBSITE ~= "" then gui.OpenURL(WEBSITE) end end,
    quit = function() RunConsoleCommand("disconnect") end,
}

hook.Add("CalcView", "OwnMenuView", function(ply, pos, angles, fov)
    if wide == 0 or ply:InVehicle() then return end
    return { origin = pos, angles = angles, fov = math.Clamp(fov + wide, 20, 130) }
end)

local function open()
    if IsValid(menu) then menu:Remove() return end
    local h = ScrH() / 1080
    menu = vgui.Create("EditablePanel")
    menu:SetSize(ScrW(), ScrH())
    menu:MakePopup()
    menu:SetAlpha(0)
    menu:AlphaTo(255, SPEED)
    menu.Paint = function(_, w, t) draw.RoundedBox(0, 0, 0, w, t, Color(0, 0, 0, DIM)) end
    menu.OnKeyCodePressed = function(self, key) if key == KEY then self:Remove() end end

    local box = vgui.Create("DPanel", menu)
    local high = (110 + (ROW + 6) * #ENTRIES) * h
    box:SetSize(ScrW() * WIDTH, high)
    box:SetPos(ScrW() * LEFT, (ScrH() - high) / 2)
    box.Paint = function(_, w, t)
        draw.RoundedBox(ROUND, 0, 0, w, t, SURFACE)
        draw.SimpleText(TITLE, "OwnMenuTitle", 18, 14, LETTERS)
        draw.SimpleText(SUBTITLE, "OwnMenuText", 18, 60 * h, ColorAlpha(LETTERS, 180))
    end
    for i, entry in ipairs(ENTRIES) do
        local button = vgui.Create("DButton", box)
        button:SetText("")
        button:SetPos(10, (100 + (i - 1) * (ROW + 6)) * h)
        button:SetSize(box:GetWide() - 20, ROW * h)
        button.Paint = function(self, w, t)
            local on = self:IsHovered()
            if on then draw.RoundedBox(ROUND * 0.6, 0, 0, w, t, ACCENT) end
            draw.SimpleText(entry.text, "OwnMenuText", 14, t / 2, on and ON or LETTERS, TEXT_ALIGN_LEFT, TEXT_ALIGN_CENTER)
            draw.SimpleText(self.value or "", "OwnMenuText", w - 14, t / 2, on and ON or LETTERS, TEXT_ALIGN_RIGHT, TEXT_ALIGN_CENTER)
        end
        button.DoClick = function(self) acts[entry.act](self) end
    end
end

concommand.Add("ownmenu", open)
hook.Add("PlayerButtonDown", "OwnMenu", function(_, key)
    if key == KEY and IsFirstTimePredicted() then open() end
end)
-- With only one player the other hook does not run on this side.
local held = false
hook.Add("Think", "OwnMenu", function()
    if not game.SinglePlayer() then return end
    local down = input.IsKeyDown(KEY)
    if down and not held and not IsValid(menu) and not gui.IsConsoleVisible() then open() end
    held = down
end)
