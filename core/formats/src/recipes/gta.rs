//! GTA V with FiveM, MTA, San Andreas and GTA IV.

use super::{Ask::*, In, Need, Recipe, clean, number, recipes, token};
use crate::{Result, err, games::Made, gtav::{fivem, textures}};
use std::fmt::Write;

const NONE: Need = Need::Nothing;

/// A FiveM resource of scripts and files
fn resource(i: &In, files: Vec<(String, Vec<u8>)>, scripts: Vec<(&str, bool, String)>) -> Result<Made> {
    let r = fivem::Resource {
        name: i.info.id.clone(),
        author: i.info.author().into(),
        description: i.info.title.clone(),
        version: i.info.version.clone(),
        files,
        scripts: scripts.into_iter().map(|s| (s.0.to_owned(), s.1, s.2)).collect(),
    };
    let mut m = Made { files: r.build()?.into_iter().map(|f| (format!("{}/{}", i.info.id, f.0), f.1)).collect(), notes: Vec::new() };
    m.note(format!("Put the folder {} into resources of your server and write ensure {0} into server.cfg", i.info.id));
    Ok(m)
}

/// Adds lines to the manifest
fn manifest(m: &mut Made, text: &str) {
    if let Some(f) = m.files.iter_mut().find(|f| f.0.ends_with("fxmanifest.lua")) {
        f.1.extend(text.as_bytes());
    }
}

const PARTS: &[(&str, &str)] = &[("jbib", "Top"), ("lowr", "Trousers"), ("uppr", "Arms and gloves"), ("feet", "Shoes"), ("accs", "Undershirt"), ("teef", "Scarf and chain"), ("berd", "Mask"), ("hand", "Bag"), ("task", "Vest"), ("decl", "Print on the top")];
const MODELS: &[(&str, &str)] = &[("mp_m_freemode_01", "Man"), ("mp_f_freemode_01", "Woman")];

pub const FIVEM: &[Recipe] = recipes! {
    "Weapon feel", "Damage and recoil of weapons", NONE, [
        "list" "Weapons" "Name of the weapon, damage, recoil. 1 is as in the game" Lines("WEAPON_PISTOL, 1.0, 0.5\nWEAPON_CARBINERIFLE, 1.2, 0.6"),
        "melee" "Fists and knives" "Damage, 1 is as in the game" Number(0.0, 5.0, 1.0),
        "reload" "Reload by itself" "When the magazine is empty" Switch(true),
    ] => |i| {
        let mut list = String::new();
        for r in i.rows("list", 3)? {
            let _ = writeln!(list, "    {{ name = `{}`, damage = {:.3}, recoil = {:.3} }},", token(&r[0], "weapon")?, number(&r, 1, "the damage")?.clamp(0.0, 100.0), number(&r, 2, "the recoil")?.clamp(0.0, 10.0));
        }
        let text = format!("-- Damage and recoil of weapons\nlocal weapons = {{\n{list}}}\nlocal usual = {{}}\n\nCitizen.CreateThread(function()\n    SetWeaponsNoAutoreload({})\n    while true do\n        for _, w in ipairs(weapons) do\n            usual[w.name] = usual[w.name] or GetWeaponRecoilShakeAmplitude(w.name)\n            SetWeaponDamageModifier(w.name, w.damage)\n            SetWeaponRecoilShakeAmplitude(w.name, usual[w.name] * w.recoil)\n        end\n        SetPlayerMeleeWeaponDamageModifier(PlayerId(), {:.2})\n        Citizen.Wait(2000)\n    end\nend)\n", !i.on("reload"), i.num("melee"));
        resource(i, vec![], vec![("client", false, text)])
    };
    "Tattoo", "Your picture as a tattoo", Need::Picture, [
        "zone" "Place" "" Choice(&[("ZONE_TORSO", "Chest and back"), ("ZONE_LEFT_ARM", "Left arm"), ("ZONE_RIGHT_ARM", "Right arm"), ("ZONE_LEFT_LEG", "Left leg"), ("ZONE_RIGHT_LEG", "Right leg"), ("ZONE_HEAD", "Head")]),
        "x" "Across" "Place on the skin, 0 to 1" Number(0.0, 1.0, 0.5),
        "y" "Down" "Place on the skin, 0 to 1" Number(0.0, 1.0, 0.3),
        "size" "Size" "" Number(0.02, 1.0, 0.25),
        "turn" "Turned" "Degrees" Number(-180.0, 180.0, 0.0),
    ] => |i| {
        let (id, set) = (&i.info.id, format!("{}_overlays", i.info.id));
        let ytd = textures::build(&[textures::New::Picture(id.clone(), &i.picture(512, 512))])?.write()?;
        let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<PedDecorationCollection>\n  <bRequiredForSync value=\"true\" />\n  <presets>\n    <Item>\n      <uvPos x=\"{:.4}\" y=\"{:.4}\" />\n      <scale x=\"{2:.4}\" y=\"{2:.4}\" />\n      <rotation value=\"{3:.3}\" />\n      <nameHash>{id}</nameHash>\n      <txdHash>{id}</txdHash>\n      <txtHash>{id}</txtHash>\n      <zone>{4}</zone>\n      <type>TYPE_TATTOO</type>\n      <faction>FM</faction>\n      <garment>All</garment>\n      <gender>GENDER_DONTCARE</gender>\n      <award />\n      <awardLevel />\n    </Item>\n  </presets>\n  <nameHash>{set}</nameHash>\n</PedDecorationCollection>\n", i.num("x"), 1.0 - i.num("y"), i.num("size"), i.num("turn"), i.get("zone"));
        let script = format!("-- /{id} puts the tattoo on and takes it off\nlocal on = false\nRegisterCommand('{id}', function()\n    local ped = PlayerPedId()\n    on = not on\n    if on then\n        AddPedDecorationFromHashes(ped, `{set}`, `{id}`)\n    else\n        ClearPedDecorations(ped)\n    end\nend, false)\n");
        let mut m = resource(i, vec![(format!("{id}.ytd"), ytd), (format!("{set}.xml"), xml.into_bytes())], vec![("client", false, script)])?;
        manifest(&mut m, &format!("\ndata_file 'PED_OVERLAY_FILE' 'data/{set}.xml'\n"));
        m.note(format!("In the game: /{id}. Taking it off takes off all tattoos"));
        m.note("The picture needs a see-through background (.png)");
        Ok(m)
    };
    "Picture on clothes", "A new look for clothes of the game", Need::Picture, [
        "who" "For" "" Choice(MODELS),
        "part" "Piece" "" Choice(PARTS),
        "number" "Number" "Number of the piece, as clothing menus show it" Number(0.0, 400.0, 0.0),
        "letter" "Color" "a is the first one" Choice(&[("a", "a"), ("b", "b"), ("c", "c"), ("d", "d"), ("e", "e"), ("f", "f"), ("g", "g"), ("h", "h")]),
        "skin" "Skin is seen" "For pieces that leave skin free" Switch(false),
    ] => |i| {
        let name = format!("{}_diff_{:03}_{}_{}", i.get("part"), i.whole("number"), i.get("letter"), if i.on("skin") { "whi" } else { "uni" });
        let ytd = textures::build(&[textures::New::Picture(name.clone(), &i.picture(1024, 1024))])?.write()?;
        let mut m = resource(i, vec![(format!("{}^{name}.ytd", i.get("who")), ytd)], vec![])?;
        m.note("The picture has to have the layout of the piece. Export the old one under YTD Textures and paint over it");
        m.note("This replaces a piece of the base game. Pieces of later updates have another name in front of the ^");
        Ok(m)
    };
    "Own person", "A finished model of a person, to play as or for others", Need::Files { ends: &["yft", "ydd", "ytd", "ymt"], one: false, free: false }, [
        "kind" "Body" "" Choice(&[("male", "Man"), ("female", "Woman")]),
    ] => |i| {
        let name = i.files.iter().find(|f| f.0.to_lowercase().ends_with(".yft")).map(|f| f.0[..f.0.len() - 4].to_owned());
        let Some(name) = name else { return err("The .yft with the skeleton is missing. A person has .yft, .ydd, .ytd and .ymt with the same name") };
        token(&name, "name for a model")?;
        let (c, g, cap, move_) = if i.get("kind") == "male" { ("MALE", "male", "Male", "m") } else { ("FEMALE", "female", "Female", "f") };
        let fields: [(&str, String); 46] = [
            ("Name", name.clone()), ("PropsName", "null".into()), ("ClipDictionaryName", format!("move_{move_}@generic")), ("BlendShapeFileName", "null".into()), ("ExpressionSetName", format!("expr_set_ambient_{g}")),
            ("ExpressionDictionaryName", "null".into()), ("ExpressionName", "null".into()), ("Pedtype", format!("CIV{c}")), ("MovementClipSet", format!("move_{move_}@generic")), ("StrafeClipSet", "move_ped_strafing".into()),
            ("MovementToStrafeClipSet", "move_ped_to_strafe".into()), ("InjuredStrafeClipSet", "move_strafe_injured".into()), ("FullBodyDamageClipSet", "dam_ko".into()), ("AdditiveDamageClipSet", "dam_ad".into()),
            ("DefaultGestureClipSet", format!("ANIM_GROUP_GESTURE_{}_GENERIC", move_.to_uppercase())), ("FacialClipsetGroupName", format!("facial_clipset_group_gen_{g}")), ("DefaultVisemeClipSet", format!("ANIM_GROUP_VISEMES_{}_LO", move_.to_uppercase())),
            ("SidestepClipSet", "CLIP_SET_ID_INVALID".into()), ("PoseMatcherName", cap.into()), ("PoseMatcherProneName", format!("{cap}_prone")), ("GetupSetHash", "NMBS_SLOW_GETUPS".into()), ("CreatureMetadataName", "null".into()),
            ("DecisionMakerName", "DEFAULT".into()), ("MotionTaskDataSetName", "STANDARD_PED".into()), ("DefaultTaskDataSetName", "STANDARD_PED".into()), ("PedCapsuleName", format!("STANDARD_{c}")), ("PedLayoutName", String::new()),
            ("PedComponentSetName", String::new()), ("PedComponentClothName", String::new()), ("PedIKSettingsName", String::new()), ("TaskDataName", String::new()), ("RelationshipGroup", format!("CIV{c}")), ("NavCapabilitiesName", "STANDARD_PED".into()),
            ("PerceptionInfo", "DEFAULT_PERCEPTION".into()), ("DefaultBrawlingStyle", "BS_AI".into()), ("DefaultUnarmedWeapon", "WEAPON_UNARMED".into()), ("Personality", format!("Streamed_{cap}")), ("CombatInfo", "DEFAULT".into()),
            ("VfxInfoName", "VFXPEDINFO_HUMAN_GENERIC".into()), ("AmbientClipsForFlee", "FLEE".into()), ("AbilityType", "SAT_NONE".into()), ("ThermalBehaviour", "TB_WARM".into()), ("SuperlodType", "SLOD_HUMAN".into()),
            ("ScenarioPopStreamingSlot", "SCENARIO_POP_STREAMING_NORMAL".into()), ("DefaultSpawningPreference", "DSP_NORMAL".into()), ("Radio1", "RADIO_GENRE_GENERAL".into()),
        ];
        let flags = [("IsStreamedGfx", "false"), ("AmbulanceShouldRespondTo", "true"), ("CanRideBikeWithNoHelmet", "false"), ("CanSpawnInCar", "true"), ("IsHeadBlendPed", "false"), ("bOnlyBulkyItemVariations", "false"), ("MinActivationImpulse", "20.0"), ("Stubble", "0.0"), ("HDDist", "3.0"), ("TargetingThreatModifier", "1.0"), ("KilledPerceptionRangeModifer", "-1.0"), ("DefaultRemoveRangeMultiplier", "1.0"), ("AllowCloseSpawning", "false")];
        let mut item = String::new();
        fields.iter().for_each(|(k, v)| { let _ = if v.is_empty() { writeln!(item, "      <{k} />") } else { writeln!(item, "      <{k}>{v}</{k}>") }; });
        flags.iter().for_each(|(k, v)| { let _ = writeln!(item, "      <{k} value=\"{v}\" />"); });
        let meta = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CPedModelInfo__InitDataList>\n  <InitDatas>\n    <Item>\n{item}    </Item>\n  </InitDatas>\n</CPedModelInfo__InitDataList>\n");
        let script = format!("-- /{0} turns you into this person\nRegisterCommand('{0}', function()\n    local model = `{name}`\n    RequestModel(model)\n    local wait = GetGameTimer() + 10000\n    while not HasModelLoaded(model) and GetGameTimer() < wait do Citizen.Wait(50) end\n    if HasModelLoaded(model) then\n        SetPlayerModel(PlayerId(), model)\n        SetPedDefaultComponentVariation(PlayerPedId())\n        SetModelAsNoLongerNeeded(model)\n    end\nend, false)\n", i.info.id);
        let mut files = i.files.to_vec();
        files.push(("peds.meta".into(), meta.into_bytes()));
        let mut m = resource(i, files, vec![("client", false, script)])?;
        if !String::from_utf8_lossy(&m.files[0].1).contains("PED_METADATA_FILE") {
            manifest(&mut m, "\ndata_file 'PED_METADATA_FILE' 'data/peds.meta'\n");
        }
        m.note(format!("In the game: /{}", i.info.id));
        Ok(m)
    };
    "Emotes", "Animations of the game, or your own, as commands", Need::Files { ends: &["ycd"], one: false, free: true }, [
        "list" "Emotes" "Command, dictionary, animation, and loop or once" Lines("wave2, anim@mp_player_intcelebrationfemale@wave, wave, once\nlean2, amb@world_human_leaning@male@wall@back@foot_up@idle_a, idle_a, loop"),
        "walk" "Walk while it plays" "Only the upper body moves" Switch(true),
    ] => |i| {
        let mut list = String::new();
        for r in i.rows("list", 3)? {
            let _ = writeln!(list, "    ['{}'] = {{ dict = '{}', clip = '{}', loop = {} }},", token(&r[0], "command")?, token(&r[1], "dictionary")?, token(&r[2], "animation")?, r.get(3).is_none_or(|v| v != "once"));
        }
        let script = format!("-- Each emote is a command. X stops it.\nlocal emotes = {{\n{list}}}\nlocal walk = {}\nlocal playing = false\n\nlocal function play(e)\n    RequestAnimDict(e.dict)\n    local wait = GetGameTimer() + 5000\n    while not HasAnimDictLoaded(e.dict) do\n        if GetGameTimer() > wait then return print('The dictionary ' .. e.dict .. ' was not found') end\n        Citizen.Wait(10)\n    end\n    local flag = (e.loop and 1 or 0) + (walk and 48 or 0)\n    TaskPlayAnim(PlayerPedId(), e.dict, e.clip, 4.0, -4.0, -1, flag, 0.0, false, false, false)\n    RemoveAnimDict(e.dict)\n    playing = true\nend\n\nfor name, e in pairs(emotes) do\n    RegisterCommand(name, function() play(e) end, false)\nend\n\nCitizen.CreateThread(function()\n    while true do\n        Citizen.Wait(playing and 0 or 300)\n        if playing and IsControlJustPressed(0, 73) then\n            ClearPedTasks(PlayerPedId())\n            playing = false\n        end\n    end\nend)\n", i.on("walk"));
        resource(i, i.files.to_vec(), vec![("client", false, script)])
    };
    "People standing around", "Persons at places you choose, with an animation", NONE, [
        "list" "People" "Model, x, y, z, direction, then dictionary and animation if you like" Lines("a_m_y_business_01, 195.2, -933.8, 30.7, 140\ns_m_y_cop_01, 199.4, -935.1, 30.7, 90, amb@world_human_cop_idles@male@idle_b, idle_e"),
        "safe" "Nobody can hurt them" "" Switch(true),
    ] => |i| {
        let mut list = String::new();
        for r in i.rows("list", 5)? {
            let p: Vec<f32> = (1..5).map(|k| number(&r, k, "the place")).collect::<Result<_>>()?;
            let _ = write!(list, "    {{ model = `{}`, at = vector3({:.3}, {:.3}, {:.3}), to = {:.1}", token(&r[0], "model")?, p[0], p[1], p[2], p[3]);
            if let (Some(d), Some(c)) = (r.get(5).filter(|d| !d.is_empty()), r.get(6)) {
                let _ = write!(list, ", dict = '{}', clip = '{}'", token(d, "dictionary")?, token(c, "animation")?);
            }
            list += " },\n";
        }
        let script = format!("-- People are made when you come near and go when you leave\nlocal people = {{\n{list}}}\nlocal safe = {}\n\nlocal function make(p)\n    RequestModel(p.model)\n    local wait = GetGameTimer() + 5000\n    while not HasModelLoaded(p.model) do\n        if GetGameTimer() > wait then return end\n        Citizen.Wait(20)\n    end\n    local ped = CreatePed(4, p.model, p.at.x, p.at.y, p.at.z - 1.0, p.to, false, false)\n    SetModelAsNoLongerNeeded(p.model)\n    FreezeEntityPosition(ped, true)\n    SetBlockingOfNonTemporaryEvents(ped, true)\n    if safe then SetEntityInvincible(ped, true) end\n    if p.dict then\n        RequestAnimDict(p.dict)\n        while not HasAnimDictLoaded(p.dict) and GetGameTimer() < wait do Citizen.Wait(20) end\n        TaskPlayAnim(ped, p.dict, p.clip, 8.0, 0.0, -1, 1, 0.0, false, false, false)\n    end\n    return ped\nend\n\nCitizen.CreateThread(function()\n    while true do\n        local me = GetEntityCoords(PlayerPedId())\n        for _, p in ipairs(people) do\n            local near = #(me - p.at) < 60.0\n            if near and not p.ped then\n                p.ped = make(p)\n            elseif not near and p.ped then\n                DeleteEntity(p.ped)\n                p.ped = nil\n            end\n        end\n        Citizen.Wait(1000)\n    end\nend)\n\nAddEventHandler('onResourceStop', function(name)\n    if name ~= GetCurrentResourceName() then return end\n    for _, p in ipairs(people) do if p.ped then DeleteEntity(p.ped) end end\nend)\n", i.on("safe"));
        resource(i, vec![], vec![("client", false, script)])
    };
    "Places on the map", "Icons on the map, and teleports between places", NONE, [
        "blips" "Icons" "Name, x, y, z, number of the icon, number of the color" Lines("Garage, 215.8, -810.1, 30.7, 357, 3\nClub, 127.9, -1298.5, 29.2, 121, 48"),
        "jumps" "Teleports" "Name, from x, y, z, to x, y, z" Lines("Roof, 215.0, -805.0, 30.8, -75.0, -818.0, 326.2"),
    ] => |i| {
        let (mut blips, mut jumps) = (String::new(), String::new());
        for r in i.rows("blips", 6)? {
            let n: Vec<f32> = (1..6).map(|k| number(&r, k, "each part after the name")).collect::<Result<_>>()?;
            let _ = writeln!(blips, "    {{ name = '{}', at = vector3({:.2}, {:.2}, {:.2}), icon = {}, color = {} }},", r[0], n[0], n[1], n[2], n[3] as i32, n[4] as i32);
        }
        for r in i.rows("jumps", 7)? {
            let n: Vec<f32> = (1..7).map(|k| number(&r, k, "each part after the name")).collect::<Result<_>>()?;
            let _ = writeln!(jumps, "    {{ name = '{}', from = vector3({:.2}, {:.2}, {:.2}), to = vector3({:.2}, {:.2}, {:.2}) }},", r[0], n[0], n[1], n[2], n[3], n[4], n[5]);
        }
        let script = format!("local blips = {{\n{blips}}}\nlocal jumps = {{\n{jumps}}}\n\nCitizen.CreateThread(function()\n    for _, b in ipairs(blips) do\n        local blip = AddBlipForCoord(b.at.x, b.at.y, b.at.z)\n        SetBlipSprite(blip, b.icon)\n        SetBlipColour(blip, b.color)\n        SetBlipScale(blip, 0.8)\n        SetBlipAsShortRange(blip, true)\n        BeginTextCommandSetBlipName('STRING')\n        AddTextComponentSubstringPlayerName(b.name)\n        EndTextCommandSetBlipName(blip)\n    end\nend)\n\nlocal function help(text)\n    BeginTextCommandDisplayHelp('STRING')\n    AddTextComponentSubstringPlayerName(text)\n    EndTextCommandDisplayHelp(0, false, true, -1)\nend\n\nlocal function go(to)\n    local ped = PlayerPedId()\n    DoScreenFadeOut(400)\n    Citizen.Wait(500)\n    SetEntityCoords(ped, to.x, to.y, to.z, false, false, false, false)\n    Citizen.Wait(500)\n    DoScreenFadeIn(400)\nend\n\nCitizen.CreateThread(function()\n    while true do\n        local pause = 700\n        local me = GetEntityCoords(PlayerPedId())\n        for _, j in ipairs(jumps) do\n            for _, way in ipairs({{ {{ j.from, j.to }}, {{ j.to, j.from }} }}) do\n                local far = #(me - way[1])\n                if far < 20.0 then\n                    pause = 0\n                    DrawMarker(1, way[1].x, way[1].y, way[1].z - 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.2, 1.2, 0.6, 90, 160, 255, 120, false, false, 2, false, nil, nil, false)\n                    if far < 1.3 then\n                        help('~INPUT_CONTEXT~ ' .. j.name)\n                        if IsControlJustPressed(0, 38) then go(way[2]) end\n                    end\n                end\n            end\n        end\n        Citizen.Wait(pause)\n    end\nend)\n");
        resource(i, vec![], vec![("client", false, script)])
    };
    "Traffic and people", "How full the streets are, and whether police comes", NONE, [
        "cars" "Cars driving" "1 is as in the game" Number(0.0, 3.0, 0.6),
        "parked" "Cars parked" "1 is as in the game" Number(0.0, 3.0, 0.6),
        "people" "People" "1 is as in the game" Number(0.0, 3.0, 0.8),
        "police" "Police comes" "" Switch(true),
        "boats" "Boats and trash trucks" "" Switch(true),
    ] => |i| {
        let script = format!("local cars, parked, people = {:.2}, {:.2}, {:.2}\nlocal police, extra = {}, {}\n\nCitizen.CreateThread(function()\n    SetGarbageTrucks(extra)\n    SetRandomBoats(extra)\n    for n = 1, 15 do EnableDispatchService(n, police) end\n    if not police then SetMaxWantedLevel(0) end\n    while true do\n        -- these count for one picture only\n        SetVehicleDensityMultiplierThisFrame(cars)\n        SetRandomVehicleDensityMultiplierThisFrame(cars)\n        SetParkedVehicleDensityMultiplierThisFrame(parked)\n        SetPedDensityMultiplierThisFrame(people)\n        SetScenarioPedDensityMultiplierThisFrame(people, people)\n        Citizen.Wait(0)\n    end\nend)\n", i.num("cars"), i.num("parked"), i.num("people"), i.on("police"), i.on("boats"));
        resource(i, vec![], vec![("client", false, script)])
    };
    "Emergency lights", "Flashing lights with a rhythm of your own", NONE, [
        "id" "Number" "Nobody else on your server may use it" Number(1.0, 65535.0, 3100.0),
        "speed" "Flashes a minute" "" Number(60.0, 1200.0, 600.0),
        "left" "Color on the left" "" Color([255, 20, 20]),
        "right" "Color on the right" "" Color([20, 60, 255]),
        "pattern" "Rhythm" "1 is on, 0 is off, up to 32 steps" Text("11001100110011000000000000000000"),
        "count" "Lights" "siren1 to siren20 of the model" Number(2.0, 20.0, 8.0),
        "bright" "Brightness" "" Number(0.1, 10.0, 1.0),
    ] => sirens;
    "Radar map", "Your picture as the map and radar", Need::Picture, [
        "side" "Sharpness" "Pixels of each of the six parts" Choice(&[("1024", "1024"), ("512", "512"), ("2048", "2048")]),
    ] => |i| {
        let side = i.whole("side") as u32;
        let whole = i.picture(side * 2, side * 3);
        let mut files = Vec::new();
        for (y, x) in (0..3u32).flat_map(|y| (0..2u32).map(move |x| (y, x))) {
            let row = |r: u32| { let at = (((y * side + r) * side * 2 + x * side) * 4) as usize; &whole.rgba[at..at + side as usize * 4] };
            let part = crate::texture::Image { width: side, height: side, rgba: (0..side).flat_map(|r| row(r).to_vec()).collect() };
            let name = format!("minimap_sea_{y}_{x}");
            files.push((format!("{name}.ytd"), textures::build(&[textures::New::Picture(name, &part)])?.write()?));
        }
        let mut m = resource(i, files, vec![])?;
        m.note("The picture is cut into 2 x 3 parts, the north on top. Use one that is 2 wide and 3 high");
        Ok(m)
    };
    "Own sound", "A sound at a place, or as a command for all players near you", Need::Files { ends: &["ogg", "mp3", "wav"], one: true, free: false }, [
        "volume" "Volume" "" Number(0.0, 1.0, 0.5),
        "range" "Heard up to" "Meters" Number(2.0, 300.0, 30.0),
        "place" "At a place" "x, y, z, or the word me for the command only" Text("me"),
        "loop" "Again and again" "Only at a place" Switch(false),
    ] => own_sound;
};

fn sirens(i: &In) -> Result<Made> {
    let pattern = i.get("pattern");
    if pattern.len() > 32 || !pattern.chars().all(|c| matches!(c, '0' | '1')) {
        return err("Rhythm: up to 32 signs, only 0 and 1");
    }
    let steps = |t: &str| u32::from_str_radix(&format!("{t:0<32}"), 2).unwrap_or(0);
    let left = steps(&pattern);
    // the other side flashes half a pattern later
    let right = left.rotate_right(4);
    let hex = |c: [u8; 3]| format!("0xFF{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    let mut list = String::new();
    let n = i.whole("count");
    for k in 0..n {
        let (color, rhythm) = if k % 2 == 0 { (hex(i.color("left")), left) } else { (hex(i.color("right")), right) };
        let light = |tag: &str| format!("            <{tag}>\n              <delta value=\"0.00000000\" />\n              <start value=\"0.00000000\" />\n              <speed value=\"0.00000000\" />\n              <sequencer value=\"{rhythm}\" />\n              <multiples value=\"1\" />\n              <direction value=\"true\" />\n              <syncToBpm value=\"true\" />\n            </{tag}>\n");
        let b = i.num("bright");
        let _ = write!(list, "          <Item>\n{}{}            <corona>\n              <intensity value=\"{:.4}\" />\n              <size value=\"0.80000000\" />\n              <pull value=\"0.10000000\" />\n              <faceCamera value=\"false\" />\n            </corona>\n            <color value=\"{color}\" />\n            <intensity value=\"{b:.4}\" />\n            <lightGroup value=\"1\" />\n            <rotate value=\"false\" />\n            <scale value=\"true\" />\n            <scaleFactor value=\"2\" />\n            <flash value=\"true\" />\n            <light value=\"true\" />\n            <spotLight value=\"true\" />\n            <castShadows value=\"false\" />\n          </Item>\n", light("rotation"), light("flashiness"), b * 50.0);
    }
    let meta = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CVehicleModelInfoVarGlobal>\n  <Kits />\n  <Lights />\n  <Sirens>\n    <Item>\n      <id value=\"{}\" />\n      <name>{}</name>\n      <timeMultiplier value=\"1.00000000\" />\n      <lightFalloffMax value=\"100.00000000\" />\n      <lightFalloffExponent value=\"100.00000000\" />\n      <lightInnerConeAngle value=\"2.29061000\" />\n      <lightOuterConeAngle value=\"70.00000000\" />\n      <lightOffset value=\"0.00000000\" />\n      <textureName>VehicleLight_sirenlight</textureName>\n      <sequencerBpm value=\"{}\" />\n      <leftHeadLight><sequencer value=\"0\" /></leftHeadLight>\n      <rightHeadLight><sequencer value=\"0\" /></rightHeadLight>\n      <leftTailLight><sequencer value=\"0\" /></leftTailLight>\n      <rightTailLight><sequencer value=\"0\" /></rightTailLight>\n      <leftHeadLightMultiples value=\"1\" />\n      <rightHeadLightMultiples value=\"1\" />\n      <leftTailLightMultiples value=\"1\" />\n      <rightTailLightMultiples value=\"1\" />\n      <useRealLights value=\"true\" />\n      <sirens>\n{list}      </sirens>\n    </Item>\n  </Sirens>\n</CVehicleModelInfoVarGlobal>\n", i.whole("id"), i.info.id, i.whole("speed"));
    let mut m = resource(i, vec![("carcols.meta".into(), meta.into_bytes())], vec![])?;
    m.note(format!("In carvariations.meta of your car write <sirenSettings value=\"{}\" />. The model needs the bones siren1 to siren{n}", i.whole("id")));
    Ok(m)
}

fn own_sound(i: &In) -> Result<Made> {
    let Some((name, data)) = i.file() else { return err("Choose a sound first") };
    let file = format!("sound.{}", clean(name).rsplit('.').next().unwrap_or("ogg"));
    let at = i.get("place");
    let place = if at == "me" { None } else {
        let p: Vec<f32> = at.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        if p.len() != 3 { return err("At a place: three numbers with commas between them, or the word me"); }
        Some(p)
    };
    let (id, volume, range) = (&i.info.id, i.num("volume"), i.num("range"));
    let html = format!("<!DOCTYPE html>\n<html><body><script>\nconst sound = new Audio('{file}');\nwindow.addEventListener('message', (e) => {{\n  const d = e.data;\n  if (d.volume !== undefined) sound.volume = Math.max(0, Math.min(1, d.volume));\n  if (d.loop !== undefined) sound.loop = d.loop;\n  if (d.play) {{ sound.currentTime = 0; sound.play(); }}\n  if (d.stop) sound.pause();\n}});\n</script></body></html>\n");
    let head = format!("local volume, range = {volume:.3}, {range:.1}\n\n-- The further away, the quieter\nlocal function loud(from)\n    local far = #(GetEntityCoords(PlayerPedId()) - from)\n    return math.max(0.0, 1.0 - far / range) * volume\nend\n\n");
    let (client, server) = match &place {
        None => (format!("{head}RegisterNetEvent('{id}:play')\nAddEventHandler('{id}:play', function(from)\n    local v = loud(from)\n    if v > 0.0 then SendNUIMessage({{ play = true, volume = v }}) end\nend)\n"), Some(format!("-- /{id} plays the sound where you stand\nRegisterCommand('{id}', function(source)\n    if source == 0 then return end\n    TriggerClientEvent('{id}:play', -1, GetEntityCoords(GetPlayerPed(source)))\nend, false)\n"))),
        Some(p) => (format!("{head}local place = vector3({:.3}, {:.3}, {:.3})\nlocal again = {}\n\nCitizen.CreateThread(function()\n    local near = false\n    while true do\n        local v = loud(place)\n        if v > 0.0 and not near then\n            near = true\n            SendNUIMessage({{ play = true, loop = again, volume = v }})\n        elseif v <= 0.0 and near then\n            near = false\n            SendNUIMessage({{ stop = true }})\n        elseif near then\n            SendNUIMessage({{ volume = v }})\n        end\n        Citizen.Wait(near and 100 or 700)\n    end\nend)\n", p[0], p[1], p[2], i.on("loop")), None),
    };
    let mut scripts = vec![("client", false, client)];
    scripts.extend(server.map(|s| ("server", true, s)));
    let mut m = resource(i, vec![], scripts)?;
    m.text(format!("{id}/html/index.html"), html);
    m.add(format!("{id}/html/{file}"), data.clone());
    manifest(&mut m, &format!("\nui_page 'html/index.html'\n\nfiles {{\n    'html/index.html',\n    'html/{file}',\n}}\n"));
    if place.is_none() {
        m.note(format!("In the game: /{id}. Everybody near you hears it"));
    }
    m.note(".ogg works for everybody. Some builds of the game do not play .mp3");
    Ok(m)
}

// ---------------------------------------------------------------- MTA

fn mta(i: &In, scripts: &[(&str, &str, String)], files: &[(String, Vec<u8>)], kind: &str) -> Result<Made> {
    let safe = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut meta = format!("<meta>\n    <info name=\"{}\" author=\"{}\" version=\"{}\" type=\"{kind}\" />\n", safe(&i.info.title), safe(i.info.author()), safe(&i.info.version));
    let mut m = Made::default();
    let id = &i.info.id;
    for (name, side, text) in scripts {
        let _ = writeln!(meta, "    <script src=\"{name}.lua\" type=\"{side}\" />");
        m.text(format!("{id}/{name}.lua"), text.clone());
    }
    for (name, data) in files {
        let _ = writeln!(meta, "    <file src=\"{name}\" />");
        m.add(format!("{id}/{name}"), data.clone());
    }
    meta += "</meta>\n";
    m.files.insert(0, (format!("{id}/meta.xml"), meta.into_bytes()));
    m.note(format!("Put the folder {id} into mods/deathmatch/resources of your server, then: refresh, start {id}"));
    Ok(m)
}

pub const MTA: &[Recipe] = recipes! {
    "Weapon values", "Damage, range and magazine of weapons", NONE, [
        "list" "Weapons" "Name, damage, range in meters, magazine" Lines("colt 45, 30, 40, 17\nm4, 35, 100, 50"),
    ] => |i| {
        let mut list = String::new();
        for r in i.rows("list", 4)? {
            let _ = writeln!(list, "    {{ \"{}\", {}, {:.1}, {} }},", r[0].to_lowercase(), number(&r, 1, "the damage")?.clamp(0.0, 1000.0) as i32, number(&r, 2, "the range")?.clamp(1.0, 300.0), number(&r, 3, "the magazine")?.clamp(1.0, 1000.0) as i32);
        }
        let server = format!("local weapons = {{\n{list}}}\nlocal skills = {{ \"poor\", \"std\", \"pro\" }}\n\naddEventHandler(\"onResourceStart\", resourceRoot, function()\n    for _, w in ipairs(weapons) do\n        for _, skill in ipairs(skills) do\n            local good = setWeaponProperty(w[1], skill, \"damage\", w[2])\n            setWeaponProperty(w[1], skill, \"weapon_range\", w[3])\n            setWeaponProperty(w[1], skill, \"target_range\", w[3])\n            setWeaponProperty(w[1], skill, \"maximum_clip_ammo\", w[4])\n            if not good then outputDebugString(\"Weapon not found: \" .. w[1], 2) end\n        end\n    end\nend)\n\naddEventHandler(\"onResourceStop\", resourceRoot, function()\n    for _, w in ipairs(weapons) do\n        for _, skill in ipairs(skills) do\n            for _, name in ipairs({{ \"damage\", \"weapon_range\", \"target_range\", \"maximum_clip_ammo\" }}) do\n                setWeaponProperty(w[1], skill, name, getOriginalWeaponProperty(w[1], skill, name))\n            end\n        end\n    end\nend)\n");
        mta(i, &[("server", "server", server)], &[], "script")
    };
    "Picture on the world", "Replaces a texture of the game by a shader: roads, walls, billboards, cars", Need::Picture, [
        "names" "Textures" "One name on each line. * stands for anything" Lines("vehiclegrunge256\nroadnew4_*"),
        "light" "Brightness" "" Number(0.1, 3.0, 1.0),
    ] => |i| {
        let names: Vec<String> = i.rows("names", 1)?.iter().map(|r| Ok(format!("\"{}\"", if r[0].chars().all(|c| c.is_ascii_alphanumeric() || "_-*?#".contains(c)) { &r[0] } else { return err(format!("\"{}\" is no name of a texture", r[0])) }))).collect::<Result<_>>()?;
        let shader = format!("texture own;\nsampler look = sampler_state {{ Texture = (own); MinFilter = Anisotropic; MagFilter = Linear; MipFilter = Linear; }};\n\nfloat4 paint(float2 uv : TEXCOORD0, float4 light : COLOR0) : COLOR0\n{{\n    float4 c = tex2D(look, uv);\n    c.rgb *= light.rgb * {:.3};\n    c.a *= light.a;\n    return c;\n}}\n\ntechnique replace\n{{\n    pass P0\n    {{\n        PixelShader = compile ps_2_0 paint();\n    }}\n}}\n", i.num("light"));
        let client = format!("local names = {{ {} }}\n\naddEventHandler(\"onClientResourceStart\", resourceRoot, function()\n    local shader = dxCreateShader(\"look.fx\")\n    local picture = dxCreateTexture(\"look.png\")\n    if not shader or not picture then return outputChatBox(\"The shader could not be loaded\", 255, 90, 90) end\n    dxSetShaderValue(shader, \"own\", picture)\n    for _, name in ipairs(names) do engineApplyShaderToWorldTexture(shader, name) end\nend)\n", names.join(", "));
        mta(i, &[("client", "client", client)], &[("look.fx".into(), shader.into_bytes()), ("look.png".into(), i.picture(512, 512).to_png()?)], "script")
    };
    "Sky, water and weather", "Colors of sky and water, weather, time and view distance", NONE, [
        "top" "Sky above" "" Color([30, 60, 140]),
        "low" "Sky below" "" Color([240, 150, 110]),
        "water" "Water" "" Color([20, 90, 130]),
        "clear" "Water is seen through" "0 is clear, 255 is solid" Number(0.0, 255.0, 170.0),
        "weather" "Weather" "" Choice(&[("0", "Sunny"), ("7", "Cloudy"), ("8", "Rain and thunder"), ("9", "Fog"), ("19", "Sandstorm"), ("10", "Blue sky")]),
        "hour" "Time" "Hour" Number(0.0, 23.0, 18.0),
        "stop" "Time stands still" "" Switch(true),
        "far" "View distance" "Meters" Number(100.0, 3000.0, 1200.0),
        "rain" "Rain" "0 is none, 1 is a lot" Number(0.0, 2.0, 0.0),
        "waves" "Height of waves" "" Number(0.0, 10.0, 0.5),
    ] => |i| {
        let (t, l, w) = (i.color("top"), i.color("low"), i.color("water"));
        let server = format!("addEventHandler(\"onResourceStart\", resourceRoot, function()\n    setWeather({})\n    setTime({}, 0)\n    setMinuteDuration({})\n    setSkyGradient({}, {}, {}, {}, {}, {})\n    setWaterColor({}, {}, {}, {})\n    setFarClipDistance({})\n    setRainLevel({:.2})\n    setWaveHeight({:.2})\nend)\n\naddEventHandler(\"onResourceStop\", resourceRoot, function()\n    setMinuteDuration(1000)\n    resetSkyGradient()\n    resetWaterColor()\n    resetFarClipDistance()\n    resetRainLevel()\n    setWaveHeight(0)\nend)\n", i.get("weather"), i.whole("hour"), if i.on("stop") { "2147483647" } else { "1000" }, t[0], t[1], t[2], l[0], l[1], l[2], w[0], w[1], w[2], i.whole("clear"), i.whole("far"), i.num("rain"), i.num("waves"));
        mta(i, &[("server", "server", server)], &[], "script")
    };
    "Animations", "Your own .ifp as commands for the players", Need::Files { ends: &["ifp"], one: true, free: false }, [
        "list" "Animations" "Command, name in the file, loop or once" Lines("dance2, dance_loop, loop"),
    ] => |i| {
        let Some((_, data)) = i.file() else { return err("Choose an .ifp first") };
        let known = crate::gtasa::ifp::Package::read(data).map(|p| p.clips.into_iter().map(|c| c.name).collect::<Vec<_>>()).unwrap_or_default();
        let (mut list, mut lost) = (String::new(), Vec::new());
        for r in i.rows("list", 2)? {
            if !known.is_empty() && !known.iter().any(|k| k.eq_ignore_ascii_case(&r[1])) {
                lost.push(r[1].clone());
            }
            let _ = writeln!(list, "    [\"{}\"] = {{ \"{}\", {} }},", token(&r[0], "command")?, token(&r[1], "animation")?, r.get(2).is_none_or(|v| v != "once"));
        }
        let client = format!("local emotes = {{\n{list}}}\nlocal block = \"{0}\"\n\naddEventHandler(\"onClientResourceStart\", resourceRoot, function()\n    if not engineLoadIFP(\"own.ifp\", block) then outputChatBox(\"The animations could not be loaded\", 255, 90, 90) end\n    triggerServerEvent(\"{0}:ready\", resourceRoot)\nend)\n\naddEvent(\"{0}:play\", true)\naddEventHandler(\"{0}:play\", root, function(name)\n    local e = emotes[name]\n    if e then setPedAnimation(source, block, e[1], -1, e[2], false, false, false) else setPedAnimation(source, false) end\nend)\n\nfor name in pairs(emotes) do\n    addCommandHandler(name, function() triggerServerEvent(\"{0}:ask\", resourceRoot, name) end)\nend\naddCommandHandler(\"stop{0}\", function() triggerServerEvent(\"{0}:ask\", resourceRoot, \"\") end)\n", i.info.id);
        let server = format!("local ready = {{}}\n\naddEvent(\"{0}:ready\", true)\naddEventHandler(\"{0}:ready\", resourceRoot, function() ready[client] = true end)\naddEventHandler(\"onPlayerQuit\", root, function() ready[source] = nil end)\n\naddEvent(\"{0}:ask\", true)\naddEventHandler(\"{0}:ask\", resourceRoot, function(name)\n    if type(name) ~= \"string\" or #name > 40 or getPedOccupiedVehicle(client) then return end\n    local all = {{}}\n    for p in pairs(ready) do all[#all + 1] = p end\n    triggerClientEvent(all, \"{0}:play\", client, name)\nend)\n", i.info.id);
        let mut m = mta(i, &[("server", "server", server), ("client", "client", client)], &[("own.ifp".into(), data.clone())], "script")?;
        if !lost.is_empty() {
            m.note(format!("Not in this file: {}. It has: {}", lost.join(", "), known.iter().take(12).cloned().collect::<Vec<_>>().join(", ")));
        }
        m.note(format!("/stop{} stops the animation", i.info.id));
        Ok(m)
    };
    "People and vehicles", "Persons and cars at places you choose", NONE, [
        "peds" "People" "Number of the skin, x, y, z, direction" Lines("7, 2030.0, 1343.0, 10.8, 270\n280, 2033.0, 1345.0, 10.8, 180"),
        "cars" "Vehicles" "Number, x, y, z, direction" Lines("411, 2040.0, 1340.0, 10.6, 0"),
        "respawn" "Comes back after" "Seconds, for vehicles" Number(5.0, 3600.0, 120.0),
    ] => |i| {
        let list = |key: &str, lo: f32, hi: f32| -> Result<String> {
            i.rows(key, 5)?.iter().map(|r| {
                let n: Vec<f32> = (0..5).map(|k| number(r, k, "each part")).collect::<Result<_>>()?;
                if !(lo..=hi).contains(&n[0]) { return err(format!("{}: the number goes from {lo} to {hi}", n[0])); }
                Ok(format!("    {{ {}, {:.3}, {:.3}, {:.3}, {:.1} }},\n", n[0] as i32, n[1], n[2], n[3], n[4]))
            }).collect()
        };
        let server = format!("local peds = {{\n{}}}\nlocal cars = {{\n{}}}\n\naddEventHandler(\"onResourceStart\", resourceRoot, function()\n    for _, p in ipairs(peds) do\n        local ped = createPed(p[1], p[2], p[3], p[4], p[5])\n        if ped then setElementFrozen(ped, true) end\n    end\n    for _, c in ipairs(cars) do\n        local car = createVehicle(c[1], c[2], c[3], c[4], 0, 0, c[5])\n        if car then\n            toggleVehicleRespawn(car, true)\n            setVehicleIdleRespawnDelay(car, {2})\n            setVehicleRespawnDelay(car, {2})\n        end\n    end\nend)\n", list("peds", 0.0, 312.0)?, list("cars", 400.0, 611.0)?, i.whole("respawn") * 1000);
        mta(i, &[("server", "server", server)], &[], "script")
    };
    "Teleports", "Markers that bring you to another place", NONE, [
        "list" "Teleports" "Name, from x, y, z, to x, y, z" Lines("Airport, 2030.0, 1350.0, 9.8, 1685.0, 1447.0, 10.8"),
        "color" "Color" "" Color([90, 160, 255]),
    ] => |i| {
        let mut list = String::new();
        for r in i.rows("list", 7)? {
            let n: Vec<f32> = (1..7).map(|k| number(&r, k, "each part after the name")).collect::<Result<_>>()?;
            let _ = writeln!(list, "    {{ name = \"{}\", {:.3}, {:.3}, {:.3}, {:.3}, {:.3}, {:.3} }},", r[0], n[0], n[1], n[2], n[3], n[4], n[5]);
        }
        let c = i.color("color");
        let server = format!("local places = {{\n{list}}}\n\nfor _, p in ipairs(places) do\n    local marker = createMarker(p[1], p[2], p[3], \"cylinder\", 1.6, {}, {}, {}, 140)\n    addEventHandler(\"onMarkerHit\", marker, function(who, same)\n        if not same or getElementType(who) ~= \"player\" or getPedOccupiedVehicle(who) then return end\n        fadeCamera(who, false, 0.5)\n        setTimer(function()\n            if not isElement(who) then return end\n            setElementPosition(who, p[4], p[5], p[6] + 0.5)\n            fadeCamera(who, true, 0.5)\n            outputChatBox(p.name, who, {0}, {1}, {2})\n        end, 600, 1)\n    end)\nend\n", c[0], c[1], c[2]);
        mta(i, &[("server", "server", server)], &[], "script")
    };
    "Own sound", "Music or a sound at a place in the world", Need::Files { ends: &["ogg", "mp3", "wav"], one: true, free: false }, [
        "x" "x" "" Number(-10000.0, 10000.0, 2030.0),
        "y" "y" "" Number(-10000.0, 10000.0, 1343.0),
        "z" "z" "" Number(-1000.0, 10000.0, 10.8),
        "volume" "Volume" "" Number(0.0, 1.0, 0.6),
        "range" "Heard up to" "Meters" Number(2.0, 500.0, 50.0),
        "loop" "Again and again" "" Switch(true),
    ] => |i| {
        let Some((name, data)) = i.file() else { return err("Choose a sound first") };
        let file = format!("sound.{}", clean(name).rsplit('.').next().unwrap_or("mp3"));
        let client = format!("addEventHandler(\"onClientResourceStart\", resourceRoot, function()\n    local sound = playSound3D(\"{file}\", {:.3}, {:.3}, {:.3}, {})\n    if not sound then return outputChatBox(\"The sound could not be played\", 255, 90, 90) end\n    setSoundVolume(sound, {:.2})\n    setSoundMaxDistance(sound, {:.1})\n    setSoundMinDistance(sound, {:.1})\nend)\n", i.num("x"), i.num("y"), i.num("z"), i.on("loop"), i.num("volume"), i.num("range"), i.num("range") / 8.0);
        mta(i, &[("client", "client", client)], &[(file, data.clone())], "script")
    };
    "Game mode", "A simple deathmatch with points, to build on", NONE, [
        "spawns" "Where players start" "x, y, z, direction" Lines("2030.0, 1343.0, 10.8, 270\n2050.0, 1360.0, 10.8, 180"),
        "weapons" "Weapons" "Number of the weapon, shots" Lines("24, 100\n31, 300"),
        "skin" "Skin" "Number" Number(0.0, 312.0, 7.0),
        "wait" "Back after" "Seconds" Number(0.0, 60.0, 3.0),
        "win" "Points to win" "" Number(1.0, 1000.0, 20.0),
    ] => |i| {
        let list = |key: &str, n: usize| -> Result<String> { i.rows(key, n)?.iter().map(|r| Ok(format!("    {{ {} }},\n", (0..n).map(|k| number(r, k, "each part").map(|v| v.to_string())).collect::<Result<Vec<_>>>()?.join(", ")))).collect() };
        let server = format!("local spawns = {{\n{}}}\nlocal weapons = {{\n{}}}\nlocal skin, wait, win = {}, {}, {}\n\nlocal function spawn(player)\n    if not isElement(player) then return end\n    local s = spawns[math.random(#spawns)]\n    spawnPlayer(player, s[1], s[2], s[3], s[4], skin)\n    for _, w in ipairs(weapons) do giveWeapon(player, w[1], w[2]) end\n    setCameraTarget(player, player)\n    fadeCamera(player, true)\nend\n\naddEventHandler(\"onResourceStart\", resourceRoot, function()\n    for _, p in ipairs(getElementsByType(\"player\")) do\n        setElementData(p, \"points\", 0)\n        spawn(p)\n    end\nend)\n\naddEventHandler(\"onPlayerJoin\", root, function()\n    setElementData(source, \"points\", 0)\n    spawn(source)\nend)\n\naddEventHandler(\"onPlayerWasted\", root, function(_, killer)\n    if killer and isElement(killer) and getElementType(killer) == \"player\" and killer ~= source then\n        local points = (getElementData(killer, \"points\") or 0) + 1\n        setElementData(killer, \"points\", points)\n        if points >= win then\n            outputChatBox(getPlayerName(killer) .. \" wins!\", root, 120, 255, 120)\n            for _, p in ipairs(getElementsByType(\"player\")) do setElementData(p, \"points\", 0) end\n        end\n    end\n    setTimer(spawn, math.max(50, wait * 1000), 1, source)\nend)\n", list("spawns", 4)?, list("weapons", 2)?, i.whole("skin"), i.num("wait"), i.whole("win"));
        mta(i, &[("server", "server", server)], &[], "gamemode")
    };
};

// ---------------------------------------------------------------- San Andreas and GTA IV

pub const SAN: &[Recipe] = recipes! {
    "Weapon values", "Damage, range, magazine and aim in your weapon.dat", Need::Files { ends: &["weapon.dat"], one: true, free: false }, [
        "names" "Weapons" "One name on each line, as in the file, or ALL" Lines("COLT45"),
        "damage" "Damage" "1 is as in the file" Number(0.0, 20.0, 1.5),
        "range" "Range" "1 is as in the file" Number(0.1, 10.0, 1.2),
        "clip" "Magazine" "1 is as in the file" Number(0.1, 20.0, 1.0),
        "aim" "Aim" "1 is as in the file" Number(0.1, 10.0, 1.0),
    ] => |i| {
        let Some((_, data)) = i.file() else { return err("Choose weapon.dat first") };
        let names: Vec<String> = i.rows("names", 1)?.into_iter().map(|r| r[0].to_uppercase()).collect();
        let text = crate::gtasa::latin(data);
        let (mut out, mut done) = (String::new(), 0);
        for line in text.split_inclusive('\n') {
            let mut words: Vec<(usize, &str)> = Vec::new();
            let mut at = 0;
            for w in line.split(|c: char| c.is_whitespace()) {
                if !w.is_empty() { words.push((at, w)); }
                at += w.len() + line[at + w.len()..].chars().next().map_or(0, char::len_utf8);
            }
            // $ for guns: name, fire, two ranges, two models, slot, animation, magazine, damage, place, skill, points, aim
            let gun = words.len() > 16 && words[0].1 == "$" && (names.iter().any(|n| n == "ALL") || names.contains(&words[1].1.to_uppercase()));
            if !gun { out += line; continue; }
            done += 1;
            let mut line = line.to_owned();
            for (k, by, whole) in [(16, i.num("aim"), false), (10, i.num("damage"), true), (9, i.num("clip"), true), (4, i.num("range"), false), (3, i.num("range"), false)] {
                let (at, old) = words[k];
                let Ok(v) = old.parse::<f32>() else { continue };
                let new = if by == 1.0 { old.to_owned() } else if whole { format!("{}", (v * by).round().max(1.0)) } else { format!("{:.2}", v * by) };
                line.replace_range(at..at + old.len(), &new);
            }
            out += &line;
        }
        if done == 0 { return err("None of these weapons is in the file. Names stand behind the $ there, such as COLT45 or M4"); }
        let mut m = Made::default();
        m.add(format!("{}/data/weapon.dat", i.info.id), out.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect());
        m.note(format!("{done} lines were changed. Put the folder into modloader of the game"));
        Ok(m)
    };
    "Texts of the game", "Other words in menus and missions, in your .gxt", Need::Files { ends: &["gxt"], one: true, free: false }, [
        "list" "Words" "Old text = new text, one on each line" Lines("Wasted = Oops"),
    ] => |i| {
        let Some((name, data)) = i.file() else { return err("Choose a .gxt first") };
        let list: Vec<(String, String)> = i.get("list").lines().filter_map(|l| l.split_once('=')).map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned())).filter(|p| !p.0.is_empty()).collect();
        if list.is_empty() { return err("Words: write lines such as Old text = New text"); }
        let (new, count) = words(data, &list)?;
        if count == 0 { return err("None of these texts is in the file. They have to be written as in the game, with capital letters"); }
        let mut m = Made::default();
        m.add(format!("{}/text/{}", i.info.id, clean(name)), new);
        m.note(format!("{count} texts were changed. Put the folder into modloader of the game"));
        Ok(m)
    };
};

pub const FOUR: &[Recipe] = recipes! {
    "Weapon values", "Damage and magazine in your WeaponInfo.xml", Need::Files { ends: &["weaponinfo.xml"], one: true, free: false }, [
        "names" "Weapons" "One name on each line, as in the file, or ALL" Lines("PISTOL"),
        "damage" "Damage" "1 is as in the file" Number(0.0, 20.0, 1.5),
        "clip" "Magazine" "1 is as in the file" Number(0.1, 20.0, 1.0),
    ] => |i| {
        let Some((_, data)) = i.file() else { return err("Choose WeaponInfo.xml first") };
        let names: Vec<String> = i.rows("names", 1)?.into_iter().map(|r| r[0].to_uppercase()).collect();
        let text = crate::gtasa::latin(data);
        let (mut out, mut mine, mut done) = (String::new(), false, 0);
        for piece in text.split_inclusive('>') {
            let tag = piece.rsplit('<').next().unwrap_or("");
            let word = tag.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
            let value = |name: &str| piece.find(&format!("{name}=\"")).map(|a| a + name.len() + 2).and_then(|a| Some((a, a + piece[a..].find('"')?)));
            if word == "weapon" {
                let name = value("type").map_or(String::new(), |r| piece[r.0..r.1].to_uppercase());
                mine = names.iter().any(|n| n == "ALL" || *n == name);
            }
            let change = match word { "damage" => value("base").map(|r| (r, i.num("damage"))), "ammo" => value("clipsize").map(|r| (r, i.num("clip"))), _ => None };
            if let (true, Some(((a, b), by))) = (mine, change) && let Ok(v) = piece[a..b].parse::<f32>() {
                done += 1;
                out += &format!("{}{}{}", &piece[..a], (v * by).round().max(0.0), &piece[b..]);
            } else {
                out += piece;
            }
        }
        if done == 0 { return err("None of these weapons is in the file. Names stand there as type, such as PISTOL or M4"); }
        let mut m = Made::default();
        m.add(format!("{}/common/data/WeaponInfo.xml", i.info.id), out.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect());
        m.note(format!("{done} values were changed. Keep a copy of the old file before you replace it in common/data"));
        Ok(m)
    };
};

/// Exchanges whole texts in a GXT of San Andreas. Keys and tables stay.
fn words(d: &[u8], list: &[(String, String)]) -> Result<(Vec<u8>, usize)> {
    let u32_at = |p: usize| d.get(p..p + 4).map(|b| u32::from_le_bytes(b.try_into().expect("four")) as usize);
    let broken = || crate::Error("This is no .gxt of San Andreas".into());
    if d.get(..4) != Some(&[4, 0, 8, 0]) || d.get(4..8) != Some(b"TABL") {
        return Err(broken());
    }
    let tables = u32_at(8).ok_or_else(broken)? / 12;
    let (mut out, mut places, mut count) = (Vec::new(), Vec::new(), 0);
    for t in 0..tables {
        let entry = 12 + t * 12;
        let name = d.get(entry..entry + 8).ok_or_else(broken)?;
        let mut p = u32_at(entry + 8).ok_or_else(broken)?;
        places.push((name.to_vec(), out.len()));
        if t > 0 {
            out.extend(d.get(p..p + 8).ok_or_else(broken)?);
            p += 8;
        }
        if d.get(p..p + 4) != Some(b"TKEY") { return Err(broken()); }
        let keys = u32_at(p + 4).ok_or_else(broken)? / 8;
        let first = p + 8;
        let texts = first + keys * 8;
        if d.get(texts..texts + 4) != Some(b"TDAT") { return Err(broken()); }
        let (mut head, mut body): (Vec<u8>, Vec<u8>) = Default::default();
        for k in 0..keys {
            let at = texts + 8 + u32_at(first + k * 8).ok_or_else(broken)?;
            let text = d.get(at..).and_then(|r| r.split(|b| *b == 0).next()).ok_or_else(broken)?;
            head.extend((body.len() as u32).to_le_bytes());
            head.extend(d.get(first + k * 8 + 4..first + k * 8 + 8).ok_or_else(broken)?);
            match list.iter().find(|l| l.0.as_bytes() == text) {
                Some(l) => { count += 1; body.extend(l.1.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' })); }
                None => body.extend(text),
            }
            body.push(0);
        }
        body.resize(body.len().next_multiple_of(4), 0);
        for (tag, data) in [(b"TKEY", head), (b"TDAT", body)] {
            out.extend(tag);
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
        }
    }
    let start = 12 + tables * 12;
    let mut file = d[..12].to_vec();
    for (name, at) in places {
        file.extend(name);
        file.extend(((start + at) as u32).to_le_bytes());
    }
    file.extend(out);
    Ok((file, count))
}

#[cfg(test)]
pub(super) fn sample_gxt() -> Vec<u8> {
    let table = |name: Option<&[u8; 8]>, texts: &[(&str, u32)]| {
        let (mut keys, mut data, mut out) = (Vec::new(), Vec::new(), name.map_or(Vec::new(), |n| n.to_vec()));
        for (t, k) in texts {
            keys.extend((data.len() as u32).to_le_bytes());
            keys.extend(k.to_le_bytes());
            data.extend(t.as_bytes());
            data.push(0);
        }
        data.resize(data.len().next_multiple_of(4), 0);
        for (tag, d) in [(b"TKEY", keys), (b"TDAT", data)] { out.extend(tag); out.extend((d.len() as u32).to_le_bytes()); out.extend(d); }
        out
    };
    let (a, b) = (table(None, &[("Hello", 1), ("Wasted", 2)]), table(Some(b"MISS\0\0\0\0"), &[("Go", 3)]));
    let mut out = vec![4, 0, 8, 0];
    out.extend(b"TABL");
    out.extend(24u32.to_le_bytes());
    out.extend(b"MAIN\0\0\0\0");
    out.extend(36u32.to_le_bytes());
    out.extend(b"MISS\0\0\0\0");
    out.extend((36 + a.len() as u32).to_le_bytes());
    out.extend(a);
    out.extend(b);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_of_san_andreas_change() {
        let d = sample_gxt();
        let (same, n) = words(&d, &[]).unwrap();
        assert!(n == 0 && same == d);
        let (new, n) = words(&d, &[("Wasted".into(), "Oh no, not again".into()), ("Go".into(), "Run".into())]).unwrap();
        assert_eq!(n, 2);
        let (back, n) = words(&new, &[("Oh no, not again".into(), "Wasted".into()), ("Run".into(), "Go".into())]).unwrap();
        assert!(n == 2 && back == d);
        assert!(words(b"xx", &[]).is_err() && words(&d[..50], &[]).is_err());
    }

    #[test]
    fn weapons_change_in_their_place() {
        let (info, r) = (crate::games::Info::default(), &SAN[0]);
        let file = vec![("weapon.dat".to_owned(), b"# a\r\n$ COLT45\tINSTANT_HIT\t45 90 346 1 3 python 17 25 0.0 0.0 0.0 1 40 1.0 1.0\r\n$ M4 x 1 1 1 1 1 x 1 30 0 0 0 1 1 1 1\r\n".to_vec())];
        let m = r.make(&info, &r.usual(), None, &file).unwrap();
        let text = String::from_utf8(m.files[0].1.clone()).unwrap();
        assert!(text.contains("$ COLT45\tINSTANT_HIT\t54.00 108.00 346 1 3 python 17 38 0.0") && text.contains("$ M4 x 1 1 1 1 1 x 1 30 0"), "{text}");
    }
}
