//! Makes a car of GTA V ready for a FiveM server: finds what is missing, writes the data files and repairs names.

use super::{fivem::STREAMED, joaat, model::Model, rsc::Resource, textures};
use crate::games::{Guess, check::Problem, drive};
use std::collections::BTreeSet;

type Files = Vec<(String, Vec<u8>)>;

/// Data files of an add-on car
pub fn metas(model: &str, title: &str, g: &Guess) -> Files {
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
    let xyz = |tag: &str, v: [f32; 3]| format!("      <{tag} x=\"{:.3}\" y=\"{:.3}\" z=\"{:.3}\" />\n", v[0], v[1], v[2]);
    let value = |tag: &str, v: f32| format!("      <{tag} value=\"{v:.6}\" />\n");
    let mut h = format!("{head}<CHandlingDataMgr>\n  <HandlingData>\n    <Item type=\"CHandlingData\">\n      <handlingName>{}</handlingName>\n", model.to_uppercase());
    h += &value("fMass", g.drive.mass);
    let set = drive::values(&g.drive);
    h += &value("fInitialDragCoeff", 9.0);
    h += &value("fPercentSubmerged", 85.0);
    h += &xyz("vecCentreOfMassOffset", [0.0, 0.0, 0.0]);
    h += &xyz("vecInertiaMultiplier", [1.0, 1.2, 1.5]);
    for (tag, v) in [
        ("fDriveBiasFront", 0.0), ("nInitialDriveGears", 6.0), ("fInitialDriveForce", 0.33), ("fDriveInertia", 1.0), ("fClutchChangeRateScaleUpShift", 3.5), ("fClutchChangeRateScaleDownShift", 3.5), ("fInitialDriveMaxFlatVel", 155.0), ("fBrakeForce", 1.0), ("fBrakeBiasFront", 0.55), ("fHandBrakeForce", 0.7),
        ("fSteeringLock", 38.0), ("fTractionCurveMax", 2.55), ("fTractionCurveMin", 2.3), ("fTractionCurveLateral", 22.5), ("fTractionSpringDeltaMax", 0.15), ("fLowSpeedTractionLossMult", 1.1), ("fCamberStiffnesss", 0.0), ("fTractionBiasFront", 0.485), ("fTractionLossMult", 1.0),
        ("fSuspensionForce", 2.4), ("fSuspensionCompDamp", 1.4), ("fSuspensionReboundDamp", 2.3), ("fSuspensionUpperLimit", 0.09), ("fSuspensionLowerLimit", -0.11), ("fSuspensionRaise", 0.0), ("fSuspensionBiasFront", 0.49), ("fAntiRollBarForce", 0.8), ("fAntiRollBarBiasFront", 0.55), ("fRollCentreHeightFront", 0.35), ("fRollCentreHeightRear", 0.35),
        ("fCollisionDamageMult", 1.0), ("fWeaponDamageMult", 1.0), ("fDeformationDamageMult", 0.8), ("fEngineDamageMult", 1.5), ("fPetrolTankVolume", 65.0), ("fOilVolume", 5.0), ("fSeatOffsetDistX", 0.0), ("fSeatOffsetDistY", 0.0), ("fSeatOffsetDistZ", 0.0), ("nMonetaryValue", 80_000.0),
    ] {
        let v = set.iter().find(|s| s.0 == tag).map_or(v, |s| s.1);
        h += &if tag.starts_with('n') { format!("      <{tag} value=\"{v:.0}\" />\n") } else { value(tag, v) };
    }
    h += "      <strModelFlags>440010</strModelFlags>\n      <strHandlingFlags>0</strHandlingFlags>\n      <strDamageFlags>0</strDamageFlags>\n      <AIHandling>SPORTS_CAR</AIHandling>\n      <SubHandlingData>\n        <Item type=\"NULL\" />\n        <Item type=\"NULL\" />\n        <Item type=\"NULL\" />\n      </SubHandlingData>\n    </Item>\n  </HandlingData>\n</CHandlingDataMgr>\n";
    // An entry of the game keeps everything that has no value here.
    if let Some(own) = g.drive.own.iter().find(|f| f.0 == "handling.meta") {
        let item = drive::meta_with(&String::from_utf8_lossy(&own.1), &model.to_uppercase(), &g.drive);
        h = format!("{head}<CHandlingDataMgr>\n  <HandlingData>\n    {item}\n  </HandlingData>\n</CHandlingDataMgr>\n");
    }
    let name: String = title.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ').take(24).collect();
    let v = format!(r#"{head}<CVehicleModelInfo__InitDataList>
  <residentTxd>vehshare</residentTxd>
  <residentAnims />
  <InitDatas>
    <Item>
      <modelName>{model}</modelName>
      <txdName>{model}</txdName>
      <handlingId>{}</handlingId>
      <gameName>{name}</gameName>
      <vehicleMakeName />
      <expressionDictName>null</expressionDictName>
      <expressionName>null</expressionName>
      <animConvRoofDictName>null</animConvRoofDictName>
      <animConvRoofName>null</animConvRoofName>
      <animConvRoofWindowsAffected />
      <ptfxAssetName>null</ptfxAssetName>
      <audioNameHash>{}</audioNameHash>
      <layout>LAYOUT_LOW</layout>
      <coverBoundOffsets>BANSHEE_COVER_OFFSET_INFO</coverBoundOffsets>
      <explosionInfo>EXPLOSION_INFO_DEFAULT</explosionInfo>
      <scenarioLayout />
      <cameraName>FOLLOW_CHEETAH_CAMERA</cameraName>
      <aimCameraName>DEFAULT_THIRD_PERSON_VEHICLE_AIM_CAMERA</aimCameraName>
      <bonnetCameraName>VEHICLE_BONNET_CAMERA_LOW</bonnetCameraName>
      <povCameraName>DEFAULT_POV_CAMERA</povCameraName>
      <FirstPersonDriveByIKOffset x="0.000000" y="0.000000" z="0.000000" />
      <PovCameraOffset x="0.000000" y="-0.150000" z="0.640000" />
      <shouldUseCinematicViewMode value="true" />
      <shouldCameraTransitionOnClimbUpDown value="false" />
      <shouldCameraIgnoreExiting value="false" />
      <AllowPretendOccupants value="true" />
      <AllowJoyriding value="true" />
      <AllowSundayDriving value="true" />
      <AllowBodyColorMapping value="true" />
      <wheelScale value="{:.6}" />
      <wheelScaleRear value="{:.6}" />
      <dirtLevelMin value="0.000000" />
      <dirtLevelMax value="0.300000" />
      <envEffScaleMin value="0.000000" />
      <envEffScaleMax value="1.000000" />
      <envEffScaleMin2 value="0.000000" />
      <envEffScaleMax2 value="1.000000" />
      <damageMapScale value="0.600000" />
      <damageOffsetScale value="1.000000" />
      <diffuseTint value="0x00FFFFFF" />
      <steerWheelMult value="1.000000" />
      <HDTextureDist value="5.000000" />
      <lodDistances content="float_array">
        30.000000
        60.000000
        90.000000
        180.000000
        500.000000
        500.000000
      </lodDistances>
      <minSeatHeight value="0.800000" />
      <identicalModelSpawnDistance value="20" />
      <maxNumOfSameColor value="10" />
      <defaultBodyHealth value="1000.000000" />
      <pretendOccupantsScale value="1.000000" />
      <visibleSpawnDistScale value="1.000000" />
      <trackerPathWidth value="2.000000" />
      <weaponForceMult value="1.000000" />
      <frequency value="30" />
      <swankness>SWANKNESS_4</swankness>
      <maxNum value="5" />
      <flags>FLAG_SPORTS FLAG_RICH_CAR FLAG_NO_BROKEN_DOWN_SCENARIO FLAG_HAS_INTERIOR_EXTRAS</flags>
      <type>VEHICLE_TYPE_CAR</type>
      <plateType>VPT_BACK_PLATES</plateType>
      <dashboardType>VDT_BANSHEE</dashboardType>
      <vehicleClass>VC_SUPER</vehicleClass>
      <wheelType>VWT_HIEND</wheelType>
      <trailers />
      <additionalTrailers />
      <drivers />
      <extraIncludes />
      <doorsWithCollisionWhenClosed />
      <driveableDoors />
      <bumpersNeedToCollideWithMap value="false" />
      <needsRopeTexture value="false" />
      <requiredExtras />
      <rewards />
      <cinematicPartCamera>
        <Item>WHEEL_FRONT_RIGHT_CAMERA</Item>
        <Item>WHEEL_FRONT_LEFT_CAMERA</Item>
        <Item>WHEEL_REAR_RIGHT_CAMERA</Item>
        <Item>WHEEL_REAR_LEFT_CAMERA</Item>
      </cinematicPartCamera>
      <NmBraceOverrideSet />
      <buoyancySphereOffset x="0.000000" y="0.000000" z="0.000000" />
      <buoyancySphereSizeScale value="1.000000" />
      <pOverrideRagdollThreshold type="NULL" />
      <firstPersonDrivebyData>
        <Item>LOW_BANSHEE_FRONT_LEFT</Item>
        <Item>LOW_BANSHEE_FRONT_RIGHT</Item>
      </firstPersonDrivebyData>
    </Item>
  </InitDatas>
  <txdRelationships>
    <Item>
      <parent>vehicles_banshee_interior</parent>
      <child>{model}</child>
    </Item>
  </txdRelationships>
</CVehicleModelInfo__InitDataList>
"#, model.to_uppercase(), drive::sound_v(g.drive.engine), g.radius * 0.7, g.radius * 0.7);
    let colors: String = [[0, 0], [111, 111], [27, 27], [64, 64], [4, 4]].iter().map(|c| format!("        <Item>\n          <indices content=\"char_array\">\n            {}\n            {}\n            0\n            156\n            0\n            0\n          </indices>\n          <liveries />\n        </Item>\n", c[0], c[1])).collect();
    let c = format!("{head}<CVehicleModelInfoVariation>\n  <variationData>\n    <Item>\n      <modelName>{model}</modelName>\n      <colors>\n{colors}      </colors>\n      <kits>\n        <Item>0_default_modkit</Item>\n      </kits>\n      <windowsWithExposedEdges />\n      <plateProbabilities>\n        <Probabilities>\n          <Item>\n            <Name>Standard White</Name>\n            <Value value=\"100\" />\n          </Item>\n        </Probabilities>\n      </plateProbabilities>\n      <lightSettings value=\"1\" />\n      <sirenSettings value=\"0\" />\n    </Item>\n  </variationData>\n</CVehicleModelInfoVariation>\n");
    vec![("handling.meta".into(), h.into_bytes()), ("vehicles.meta".into(), v.into_bytes()), ("carvariations.meta".into(), c.into_bytes())]
}

fn between<'a>(text: &'a str, tag: &str) -> Vec<&'a str> {
    text.split(&format!("<{tag}>")).skip(1).filter_map(|t| t.split_once(&format!("</{tag}>")).map(|p| p.0.trim())).collect()
}

/// Checks the files of one or more cars and repairs what can be repaired. Tells what was done and what is left.
pub fn repair(files: &mut Files) -> (Vec<String>, Vec<Problem>) {
    let (mut done, mut problems) = (Vec::new(), Vec::new());
    let mut add = |error, title: &str, file: &str, cause: String, solution: &str| problems.push(Problem { error, title: title.into(), file: file.into(), cause, solution: solution.into() });
    let lower = |n: &str| n.to_lowercase();
    let models: BTreeSet<String> = files.iter().map(|f| lower(&f.0)).filter(|n| n.ends_with(".yft") && !n.ends_with("_hi.yft")).map(|n| n.trim_end_matches(".yft").to_owned()).collect();
    if models.is_empty() {
        add(true, "No car in the files", "", "There is no .yft".into(), "Add the model of the car");
        return (done, problems);
    }
    let mut known: BTreeSet<String> = BTreeSet::new();
    for (name, data) in files.iter().filter(|f| lower(&f.0).ends_with(".ytd")) {
        match Resource::read(data).and_then(|r| textures::all(&r)) {
            Ok(all) => known.extend(all.into_iter().map(|e| lower(&e.name))),
            Err(e) => add(true, "Textures cannot be read", name, e.to_string(), "Export the file again. Files locked by their maker stay locked"),
        }
    }
    for (name, data) in files.iter().filter(|f| STREAMED.iter().any(|e| lower(&f.0).ends_with(&format!(".{e}")))) {
        // What the file takes in memory counts, not its size on disk.
        if let Ok(r) = Resource::read(data) && r.data.len() > 16 << 20 {
            add(false, "Large for a server", name, format!("It takes {} MB of memory, 16 are recommended", r.data.len() >> 20), "Use smaller textures or fewer triangles, or players see the car late or without textures");
        }
    }
    let mut radius = 0.35;
    for model in &models {
        let file = format!("{model}.yft");
        let data = &files.iter().find(|f| lower(&f.0) == file).expect("listed").1;
        let read = Resource::read(data).and_then(|r| { let own = textures::all(&r).unwrap_or_default(); Model::read(&r).map(|m| (m, own)) });
        match read {
            Err(e) => add(true, "Model cannot be read", &file, e.to_string(), "Export it again"),
            Ok((m, own)) => {
                let own: BTreeSet<String> = own.into_iter().map(|e| lower(&e.name)).collect();
                let missing: BTreeSet<String> = m.shaders.iter().filter_map(|s| s.diffuse.as_deref()).map(lower).filter(|t| !t.is_empty() && t != "none" && !own.contains(t) && !known.contains(t) && !t.starts_with("vehicle_generic") && !t.contains("plate")).collect();
                if !missing.is_empty() {
                    let few: Vec<&str> = missing.iter().take(8).map(String::as_str).collect();
                    add(false, "Textures not in these files", &file, format!("The model asks for {}", few.join(", ")), "If they come with the game (vehshare), everything is fine. Otherwise add them to the .ytd of the car");
                }
                let wheel: Vec<_> = m.parts.iter().filter(|p| p.wheel).flat_map(|p| p.geometry.positions.iter().map(|v| v.z)).collect();
                if wheel.is_empty() {
                    add(false, "No wheels in the model", &file, "The model has no wheels of its own".into(), "That is right for cars whose wheels the game adds");
                } else {
                    let (l, h) = wheel.iter().fold((f32::MAX, f32::MIN), |r, v| (r.0.min(*v), r.1.max(*v)));
                    radius = ((h - l) / 2.0).clamp(0.2, 0.7);
                }
            }
        }
        if !files.iter().any(|f| lower(&f.0) == format!("{model}.ytd")) {
            add(false, "No textures of its own", &file, format!("{model}.ytd is missing"), "Add it, or the car has the textures inside the model only");
        }
        if !files.iter().any(|f| lower(&f.0) == format!("{model}_hi.yft")) {
            add(false, "No finer model", &file, format!("{model}_hi.yft is missing, so the game shows the coarse model up close"), "Add it if the car has one");
        }
    }
    // Data files: what is missing is written new, what has a wrong name is repaired when only one car is meant.
    let first = models.first().expect("checked").clone();
    for kind in ["vehicles", "handling", "carvariations"] {
        let at = files.iter().position(|f| lower(&f.0).ends_with(".meta") && lower(&f.0).contains(kind));
        let Some(at) = at else {
            for model in &models {
                let g = Guess { drive: drive::Drive::default(), length: 4.5, width: 1.9, height: 1.3, wheelbase: 2.6, track_front: 1.6, track_rear: 1.6, radius, tire_width: 0.25 };
                let (name, data) = metas(model, model, &g).into_iter().find(|m| m.0.starts_with(kind)).expect("all three");
                files.push((if models.len() > 1 { format!("{model}_{name}") } else { name }, data));
            }
            done.push(format!("{kind}.meta was missing and is written with values to start from"));
            continue;
        };
        let text = String::from_utf8_lossy(&files[at].1).into_owned();
        let tag = if kind == "handling" { "handlingName" } else { "modelName" };
        let named: BTreeSet<String> = between(&text, tag).into_iter().map(lower).collect();
        let wrong = models.len() == 1 && named.len() == 1 && !named.contains(&first);
        if wrong && kind != "handling" {
            let old = named.first().expect("one").clone();
            let mut new = text.clone();
            for t in ["modelName", "txdName", "child"] {
                for value in between(&text, t).into_iter().filter(|v| lower(v) == old) {
                    new = new.replace(&format!("<{t}>{value}</{t}>"), &format!("<{t}>{first}</{t}>"));
                }
            }
            files[at].1 = new.into_bytes();
            done.push(format!("{} belonged to {old} and now belongs to {first}", files[at].0));
        } else if kind == "vehicles" {
            for model in models.iter().filter(|m| !named.contains(*m)) {
                add(true, "Car without an entry", &files[at].0, format!("{model} is not in the file"), "Add an entry with this modelName");
            }
        }
    }
    let of = |kind: &str, tag: &str| -> BTreeSet<String> { files.iter().filter(|f| lower(&f.0).ends_with(".meta") && lower(&f.0).contains(kind)).flat_map(|f| { let t = String::from_utf8_lossy(&f.1).into_owned(); between(&t, tag).into_iter().map(lower).collect::<Vec<_>>() }).collect() };
    let handlings = of("handling", "handlingName");
    let wanted = of("vehicles", "handlingId");
    if wanted.len() == 1 && handlings.len() == 1 && wanted != handlings {
        let (old, new) = (wanted.first().expect("one").clone(), handlings.first().expect("one").to_uppercase());
        for f in files.iter_mut().filter(|f| lower(&f.0).ends_with(".meta") && lower(&f.0).contains("vehicles")) {
            let text = String::from_utf8_lossy(&f.1).into_owned();
            let mut out = text.clone();
            for value in between(&text, "handlingId") {
                out = out.replace(&format!("<handlingId>{value}</handlingId>"), &format!("<handlingId>{new}</handlingId>"));
            }
            f.1 = out.into_bytes();
        }
        done.push(format!("The car asked for the handling {old}, which is not there; it uses {new} now"));
    } else {
        for h in wanted.difference(&handlings) {
            add(false, "Handling is not in the files", "vehicles.meta", format!("{h} is not in handling.meta"), "If it is one of the game, everything is fine. Otherwise correct handlingId");
        }
    }
    let mut hashes: BTreeSet<u32> = BTreeSet::new();
    for m in &models {
        if !hashes.insert(joaat(m)) {
            add(true, "Two cars the game cannot tell apart", m, "Their names have the same number".into(), "Rename one of them");
        }
    }
    problems.sort_by_key(|p: &Problem| !p.error);
    (done, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_gets_what_it_misses() {
        let yft = crate::gtav::model::tests::yft();
        let mut files: Files = vec![("MyCar.yft".into(), yft.clone())];
        let (done, problems) = repair(&mut files);
        assert_eq!((done.len(), files.len()), (3, 4), "{done:?}");
        assert!(problems.iter().all(|p| !p.error) && !problems.is_empty(), "{problems:?}");
        for f in &files[1..] {
            crate::gtav::meta::Meta::read(std::str::from_utf8(&f.1).unwrap()).unwrap();
        }
        // Data files of another car are turned to this one.
        let mut files: Files = metas("other", "Other", &Guess { drive: drive::Drive::default(), length: 1.0, width: 1.0, height: 1.0, wheelbase: 1.0, track_front: 1.0, track_rear: 1.0, radius: 0.3, tire_width: 0.2 });
        files.push(("mycar.yft".into(), yft));
        let (done, problems) = repair(&mut files);
        assert!(done.len() == 2 && problems.iter().all(|p| !p.error), "{done:?} {problems:?}");
        assert!(files.iter().filter(|f| f.0.contains("vehicles") || f.0.contains("variations")).all(|f| String::from_utf8_lossy(&f.1).contains("<modelName>mycar</modelName>")));
    }
}
