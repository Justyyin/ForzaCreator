
local WEATHERS = { "EXTRASUNNY", "CLEAR", "CLOUDS", "OVERCAST", "RAIN", "THUNDER", "FOGGY" }
local chosen, weather, hour, traffic = 1, 0, 12, 1
local open = false

local acts = {
  resume = function() open = false end,
  weather = function()
    weather = weather % #WEATHERS + 1
    game.weather(WEATHERS[weather])
    return WEATHERS[weather]
  end,
  time = function()
    hour = (hour + 1) % 24
    game.time(hour, 0)
    return hour .. ":00"
  end,
  traffic = function()
    traffic = traffic >= 1 and 0 or traffic + 0.25
    game.traffic(traffic)
    return math.floor(traffic * 100) .. " %"
  end,
  ["repair"] = function()
    if player.vehicle() then vehicle.repair() return "done" end
    return "no car"
  end,
  flip = function()
    if player.vehicle() then vehicle.flip() return "done" end
    return "no car"
  end,
}

local function draw(value)
  local text = TITLE
  for i, entry in ipairs(ENTRIES) do
    text = text .. "\n" .. (i == chosen and "> " or "   ") .. entry[1]
    if i == chosen and value then text = text .. ": " .. value end
  end
  game.help(text, 60000)
end

-- A key counts once, until it is let go.
local held = {}
local function pressed(key)
  local down = key_down(key)
  local first = down and not held[key]
  held[key] = down
  return first
end

game.ready()
game.notify(TITLE .. ": press " .. KEY)
while true do
  if pressed(KEY) then
    open = not open
    if open then draw() else game.help("", 1) end
  end
  if open then
    if pressed("DOWN") then
      chosen = chosen % #ENTRIES + 1
      draw()
    elseif pressed("UP") then
      chosen = (chosen - 2) % #ENTRIES + 1
      draw()
    elseif pressed("RETURN") then
      local act = acts[ENTRIES[chosen][2]]
      local value = act and act()
      if open then draw(value) else game.help("", 1) end
    end
  end
  wait(0)
end
