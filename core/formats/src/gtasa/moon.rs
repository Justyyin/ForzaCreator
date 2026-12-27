//! A script for San Andreas itself, run by a loader for Lua scripts: light under a car and an engine sound with its
//! turns. The functions are those of https://wiki.blast.hk/moonloader/scripting-api.

use crate::games::{drive::Drive, sound};

/// Loops of the engine between idle and redline
const LOOPS: usize = 6;

/// Files for the folder `moonloader` of the game. `size` is half the width and half the length of the car in meters.
pub fn car(model: u32, name: &str, d: &Drive, size: [f32; 2]) -> Vec<(String, Vec<u8>)> {
    let loops = sound::loops(d, LOOPS);
    let turns = loops.iter().map(|l| format!("{:.0}", l.0)).collect::<Vec<_>>().join(", ");
    let speeds = d.speeds().iter().map(|s| format!("{s:.0}")).collect::<Vec<_>>().join(", ");
    let l = &d.lights;
    let neon = l.neon.map_or_else(|| "nil".to_owned(), |c| format!("{{{}, {}, {}}}", c[0], c[1], c[2]));
    let (idle, red, changing, [half, length]) = (d.idle, d.redline, l.changing, size);
    let script = format!(r#"-- Engine sound and light under the car for model {model}
script_name('{name}')

local MODEL = {model}
-- Top speed of each gear in km/h, and the turns of the engine
local TOPS, IDLE, RED = {{{speeds}}}, {idle:.0}, {red:.0}
-- Turns of the files 1.wav, 2.wav and so on
local LOOPS = {{{turns}}}
local NEON, CHANGING = {neon}, {changing}
-- Half the width and half the length of the car in meters
local HALF, LENGTH = {half:.2}, {length:.2}
local NEAR, VOLUME = 70, 0.8

local state = require('moonloader').audiostream_state
local folder = getWorkingDirectory() .. '\\{name}\\'
local cars = {{}}

local function remove(car)
    for _, sound in ipairs(cars[car].sounds) do releaseAudioStream(sound.stream) end
    cars[car] = nil
end

local function add(car)
    local own = {{sounds = {{}}, turns = IDLE}}
    for i, turns in ipairs(LOOPS) do
        local stream = load3dAudioStream(folder .. i .. '.wav')
        if stream then
            setAudioStreamLooped(stream, true)
            setPlay3dAudioStreamAtCar(stream, car)
            setAudioStreamVolume(stream, 0)
            setAudioStreamState(stream, state.PLAY)
            own.sounds[#own.sounds + 1] = {{stream = stream, turns = turns}}
        end
    end
    cars[car] = own
end

-- The two loops around the turns now are mixed; the others are silent.
local function mix(own, on)
    local sounds = own.sounds
    for i, sound in ipairs(sounds) do
        local before, after, loud = sounds[i - 1], sounds[i + 1], 0
        if own.turns == sound.turns or (own.turns < sound.turns and not before) or (own.turns > sound.turns and not after) then
            loud = 1
        elseif before and own.turns > before.turns and own.turns < sound.turns then
            loud = math.sin((own.turns - before.turns) / (sound.turns - before.turns) * math.pi / 2)
        elseif after and own.turns > sound.turns and own.turns < after.turns then
            loud = math.cos((own.turns - sound.turns) / (after.turns - sound.turns) * math.pi / 2)
        end
        setAudioStreamVolume(sound.stream, on and loud * VOLUME or 0)
    end
end

local function shine(car)
    local r, g, b = NEON[1], NEON[2], NEON[3]
    if CHANGING then
        local t = os.clock()
        r, g, b = math.floor(127 + 127 * math.sin(t)), math.floor(127 + 127 * math.sin(t + 2.1)), math.floor(127 + 127 * math.sin(t + 4.2))
    end
    for _, along in ipairs({{-0.6, 0, 0.6}}) do
        local x, y, z = getOffsetFromCarInWorldCoords(car, 0, along * LENGTH, -0.4)
        -- 3 is the round glow; the last three numbers are red, green and blue.
        drawShadow(3, x, y, z, 0, HALF * 1.7, 150, r, g, b)
        drawLightWithRange(x, y, z, r, g, b, HALF * 3)
    end
end

function main()
    repeat wait(100) until isPlayerPlaying(PLAYER_HANDLE)
    local last = os.clock()
    while true do
        wait(0)
        local now = os.clock()
        local passed = now - last
        last = now
        local quiet = isGamePaused() or isPauseMenuActive()
        local px, py, pz = getCharCoordinates(PLAYER_PED)
        for car in pairs(cars) do
            if not doesVehicleExist(car) or getCarModel(car) ~= MODEL then remove(car) end
        end
        for _, car in ipairs(getAllVehicles()) do
            if doesVehicleExist(car) and getCarModel(car) == MODEL then
                local x, y, z = getCarCoordinates(car)
                local near = getDistanceBetweenCoords3d(x, y, z, px, py, pz) < NEAR
                if near and not cars[car] then add(car) elseif not near and cars[car] then remove(car) end
                local own = cars[car]
                if own then
                    -- The game counts in meters per second.
                    local speed = getCarSpeed(car) * 3.6
                    local turns = RED
                    for i, top in ipairs(TOPS) do
                        if speed < top * 0.95 or i == #TOPS then turns = math.max(IDLE, math.min(RED, speed / top * RED)) break end
                    end
                    own.turns = own.turns + (turns - own.turns) * math.min(1, passed / 0.15)
                    mix(own, not quiet and isCarEngineOn(car))
                    if NEON and not quiet then shine(car) end
                end
            end
        end
    end
end

function onScriptTerminate(script)
    if script == thisScript() then
        for car in pairs(cars) do remove(car) end
    end
end
"#);
    let mut files = vec![(format!("{name}.lua"), script.into_bytes())];
    files.extend(loops.into_iter().enumerate().map(|(i, l)| (format!("{name}/{}.wav", i + 1), l.1)));
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_has_its_values_and_sounds() {
        let mut d = Drive::default();
        d.lights.neon = Some([1, 2, 3]);
        let files = car(411, "infernus", &d, [1.0, 2.2]);
        let text = String::from_utf8(files[0].1.clone()).unwrap();
        assert!(files[0].0 == "infernus.lua" && files.len() == LOOPS + 1 && files[LOOPS].0 == "infernus/6.wav");
        assert!(text.contains("NEON, CHANGING = {1, 2, 3}, false") && text.contains("HALF, LENGTH = 1.00, 2.20") && text.contains("'\\\\infernus\\\\'"));
        assert!(!text.contains("{{") && files[1..].iter().all(|f| f.1.starts_with(b"RIFF")));
    }
}
