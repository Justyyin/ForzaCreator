      var hour = 0.5;
      scope.act = function (act) {
        if (act === 'resume') {
          bngApi.engineLua('simTimeAuthority.pause(false)');
        } else if (act === 'time') {
          hour = (hour + 1 / 24) % 1;
          bngApi.engineLua('local t = core_environment.getTimeOfDay(); if t then t.time = ' + hour.toFixed(4) + '; core_environment.setTimeOfDay(t) end');
        } else if (act === 'repair') {
          bngApi.engineLua('local v = be:getPlayerVehicle(0); if v then v:resetBrokenFlexMesh(); v:reset() end');
        } else if (act === 'flip') {
          bngApi.engineLua('local v = be:getPlayerVehicle(0); if v then spawn.safeTeleport(v, v:getPosition(), quatFromDir(v:getDirectionVector(), vec3(0, 0, 1))) end');
        } else if (act === 'traffic') {
          bngApi.engineLua('if gameplay_traffic.getState() == "on" then gameplay_traffic.deactivate(true) else gameplay_traffic.setupTraffic(8, 0) end');
        }
      };
