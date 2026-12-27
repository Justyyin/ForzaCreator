//! Ready-made pieces of scripts, from Vice City Studio.

/// What New script offers: title, file and a script that works
pub const SAMPLES: &[(&str, &str, &str)] = &[
    ("Empty", "script.lua", "game.notify(\"Hello from Torqsmith\")\n"),
    ("Spawn a car", "spawn-car.lua", "-- puts a car in front of the player and gets in\nlocal car = vehicle.spawn(\"italirsx\")\nplayer.enter(car)\ngame.notify(\"Enjoy the ride\")\n"),
    ("Heal and repair", "fix-me.lua", "player.heal()\nplayer.wanted(0)\nif player.vehicle() then\n  vehicle.repair()\nend\ngame.notify(\"As good as new\")\n"),
    ("Go to the waypoint", "to-waypoint.lua", "if game.waypoint() then\n  player.to_waypoint()\nelse\n  game.notify(\"Set a waypoint on the map first\")\nend\n"),
    ("Night and rain", "night.lua", "game.time(23, 0)\ngame.weather(\"RAIN\")\n"),
    ("A key that does something", "start.lua", "-- start.lua runs by itself when the game has started\ngame.ready()\ngame.notify(\"Press F6 to repair your car\")\n\nwhile true do\n  if key_down(\"F6\") and player.vehicle() then\n    vehicle.repair()\n    game.notify(\"Repaired\")\n    wait(500)\n  end\n  wait(0)\nend\n"),
    ("On and off", "invincible.lua", "-- each press turns it on or off\nlocal on = load_saved(\"invincible\") ~= \"on\"\nplayer.invincible(on)\nsave(\"invincible\", on and \"on\" or \"off\")\ngame.notify(on and \"Invincible\" or \"Mortal again\")\n"),
];

/// What Insert writes, by group
pub const PARTS: &[(&str, &[(&str, &str)])] = &[
    ("Screen", &[
        ("Notification", "game.notify(\"text\")\n"),
        ("Help text", "game.help(\"text\", 5000)\n"),
        ("Subtitle", "game.subtitle(\"text\", 4000)\n"),
        ("Big message", "game.message(\"title\", \"text\", 4)\n"),
        ("Open a website", "open_website(\"https://\")\n"),
    ]),
    ("World", &[
        ("Time of day", "game.time(12, 0)\n"),
        ("Stop the clock", "game.freeze_time(true)\n"),
        ("Weather", "game.weather(\"CLEAR\")\n"),
        ("Slow motion", "game.slow_motion(0.3)\n"),
        ("Traffic", "game.traffic(0)\n"),
        ("Waypoint", "local x, y = game.waypoint()\n"),
        ("Explosion", "game.explosion(x, y, z)\n"),
    ]),
    ("Player", &[
        ("Position", "local x, y, z = player.position()\n"),
        ("Teleport", "player.teleport(x, y, z)\n"),
        ("To the waypoint", "player.to_waypoint()\n"),
        ("Heal", "player.heal()\n"),
        ("Invincible", "player.invincible(true)\n"),
        ("Wanted level", "player.wanted(0)\n"),
        ("Give a weapon", "player.weapon(\"WEAPON_PISTOL\", 250)\n"),
        ("Put an outfit on", "player.outfit(\"3ba7edf3\")\n"),
        ("Play an animation", "player.animation(\"gameplay@locomotion@male_character@jason@special@dance@hiphop@solo@standing@idle@stance_neutral\", \"idle_lf\", true)\n"),
        ("Stop it", "player.animation()\n"),
    ]),
    ("Vehicles", &[
        ("Spawn", "local car = vehicle.spawn(\"italirsx\")\n"),
        ("Get in", "player.enter(car)\n"),
        ("Repair", "vehicle.repair()\n"),
        ("Flip upright", "vehicle.flip()\n"),
        ("Boost", "vehicle.boost(20)\n"),
        ("The car you are in", "local car = player.vehicle()\n"),
    ]),
    ("Script", &[
        ("Wait", "wait(1000)\n"),
        ("When the game is ready", "game.ready()\n"),
        ("If a key is held", "if key_down(\"F6\") then\n  \nend\n"),
        ("Again and again", "while true do\n  \n  wait(0)\nend\n"),
        ("Write into the log", "log(\"text\")\n"),
        ("Keep a value", "save(\"name\", \"value\")\n"),
        ("Read a kept value", "local value = load_saved(\"name\")\n"),
        ("Another script of the mod", "include(\"other.lua\")\n"),
    ]),
];
