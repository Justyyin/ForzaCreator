//! Tires, suspension, handling and widebody kits, as the Forza Mod Tool by JXRDN and Draff changes them.

use crate::{Database, Error, Result, err, q};
use rusqlite::{ToSql, types::Value};
use std::collections::BTreeSet;

pub(crate) type Row = Vec<(String, Value)>;

/// The car whose race setup the improved handling is based on
const DONOR: &str = "LOT_00_ExigeWTA_18";
const SPRINGS: &str = "List_SpringDamperPhysics";
const SPRING: &str = "SpringDamperPhysicsID";
const BARS: &str = "List_AntiSwayPhysics";
const BAR: &str = "AntiSwayPhysicsID";
const SUSPENSION: &str = "List_UpgradeSpringDamper";
const TIRES: &str = "List_UpgradeTireCompound";
const GRIP: &str = "List_UpgradeTireCompoundFictionModOverride";
const WEIGHT: &str = "List_UpgradeCarBodyWeight";
const CHASSIS: &str = "List_UpgradeCarBodyChassisStiffness";

const LATERAL: f64 = 1.18;
const LONGITUDINAL: f64 = 1.12;
const STIFFER_SPRINGS: f64 = 1.15;
const STIFFER_DAMPERS: f64 = 1.10;
const STIFFER_BARS: f64 = 1.20;
const AERO: f64 = 1.12;
const DOWNFORCE: f64 = 1.15;

pub(crate) const SCALARS: [&str; 12] = [
    "LatFrontScalarMax", "LatFrontScalarClamp", "LatRearScalarMax", "LatRearScalarClamp", "LongAccelFrontScalarMax",
    "LongAccelFrontScalarClamp", "LongAccelRearScalarMax", "LongAccelRearScalarClamp", "LongBrakeFrontScalarMax",
    "LongBrakeFrontScalarClamp", "LongBrakeRearScalarMax", "LongBrakeRearScalarClamp",
];
/// Tables that the improved handling changes
pub(crate) const HANDLING_TABLES: [&str; 10] = [
    SPRINGS, BARS, SUSPENSION, TIRES, GRIP, WEIGHT, CHASSIS, "List_UpgradeAntiSwayFront", "List_UpgradeAntiSwayRear", "List_AeroPhysics",
];
pub(crate) const HANDLING: [&str; 28] = [
    "FixListingRearFricScale", "FixListingNormSlip0", "FixListingNormSlip1", "FixListingSteerAngle0", "FixListingSteerAngle1",
    "BodyAeroVerticalDrag", "BodyAeroLateralDragFront", "BodyAeroLateralDragRear", "BodyAeroForwardDownforceFront",
    "BodyAeroForwardDownforceRear", "BodyAeroAngleZeroDownforce", "BodyAeroWIForceScale", "TireAeroHackShouldApply",
    "TireAeroHackMinSpringLoad", "TireAeroHackMaxSpringLoad", "SimBrakeDistance100MPH", "SimLatGees60MPH", "SimLatGees120MPH",
    "SimBrakeDistance60MPH", "HandlingRating", "BrakingRating", "GameDownforceScale", "GameDownforceScaleOffroad",
    "FrontDownforceClampKG", "RearDownforceClampKG", "Traction_Road", "Traction_OffRoad", "Traction_Snow",
];
/// Values that grow with the weight of the car
const LOADED: [&str; 23] = [
    "DefSpringRate", "MinSpringRate", "MaxSpringRate", "DefDampenBumpRate", "MinDampenBumpRate", "MaxDampenBumpRate",
    "MinDampenBumpRateHighVelocity", "MaxDampenBumpRateHighVelocity", "MinDampenBumpRateSuperHighVelocity",
    "MaxDampenBumpRateSuperHighVelocity", "DefDampenReboundRate", "MinDampenReboundRate", "MaxDampenReboundRate",
    "MinDampenReboundRateHighVelocity", "MaxDampenReboundRateHighVelocity", "MinDampenReboundRateSuperHighVelocity",
    "MaxDampenReboundRateSuperHighVelocity", "BumpStopSpringK", "BumpStopSpringKMax", "BumpStopBumpD", "BumpStopBumpDMax",
    "BumpStopReboundD", "BumpStopReboundDMax",
];
const SPRING_REST: [&str; 15] = [
    "UseProgressiveSpring", "DampenBumpHighVelocityThreshold", "DampenBumpSuperHighVelocityThreshold", "DampenReboundHighVelocityThreshold",
    "DampenReboundSuperHighVelocityThreshold", "StaticToe", "StaticCamber", "Caster", "BumpStopPowerK", "BumpStopPowerBump",
    "BumpStopPowerReb", "BumpStopGForceClamp", "RollCentreHeight", "AntiGeometryPercent", "UseBlowOffDamper",
];

/// Default, lowest and highest value
const RATES: [[&str; 3]; 3] = [
    ["DefSpringRate", "MinSpringRate", "MaxSpringRate"],
    ["DefDampenBumpRate", "MinDampenBumpRate", "MaxDampenBumpRate"],
    ["DefDampenReboundRate", "MinDampenReboundRate", "MaxDampenReboundRate"],
];
/// Lower and higher value, with what most race and drift setups of FH6 have
const PAIRS: [([&str; 2], [f64; 2]); 6] = [
    (["MinDampenBumpRateHighVelocity", "MaxDampenBumpRateHighVelocity"], [0.67, 13.33]),
    (["MinDampenBumpRateSuperHighVelocity", "MaxDampenBumpRateSuperHighVelocity"], [0.33, 6.67]),
    (["MinDampenReboundRateHighVelocity", "MaxDampenReboundRateHighVelocity"], [0.5, 10.0]),
    (["MinDampenReboundRateSuperHighVelocity", "MaxDampenReboundRateSuperHighVelocity"], [0.33, 6.67]),
    (["DampenBumpHighVelocityThreshold", "DampenBumpSuperHighVelocityThreshold"], [0.2, 1.5]),
    (["DampenReboundHighVelocityThreshold", "DampenReboundSuperHighVelocityThreshold"], [0.2, 1.5]),
];
const RATE_LIMITS: [[f64; 2]; 3] = [[40.0, 200.0], [1.0, 20.0], [1.0, 20.0]];

/// Tables whose rows belong to a body, with the name of the column
pub(crate) const BODY_TABLES: [(&str, &str); 12] = [
    (CHASSIS, "CarbodyId"), ("List_UpgradeCarBodyFrontBumper", "CarBodyID"), ("List_UpgradeCarBodyHood", "CarBodyID"),
    ("List_UpgradeCarBodyRearBumper", "CarBodyID"), ("List_UpgradeCarBodySideSkirt", "CarBodyID"),
    ("List_UpgradeCarBodyTireAspectRatioFront", "CarBodyId"), ("List_UpgradeCarBodyTireAspectRatioRear", "CarBodyId"),
    ("List_UpgradeCarBodyTireWidthFront", "CarBodyId"), ("List_UpgradeCarBodyTireWidthRear", "CarBodyId"),
    ("List_UpgradeCarBodyTrackSpacingFront", "CarBodyId"), ("List_UpgradeCarBodyTrackSpacingRear", "CarBodyId"), (WEIGHT, "CarBodyId"),
];
/// Column of the ready-made tunes that names a part of these tables
const PRESETS: [&str; 12] = [
    "ChassisStiffness", "FrontBumper", "Hood", "RearBumper", "SideSkirts", "FrontAspectRatio", "RearAspectRatio", "TireWidthFront",
    "TireWidthRear", "TrackSpacingFront", "TrackSpacingRear", "WeightReduction",
];
/// Visible parts, of which a kit only gets the one from the factory
const PANELS: std::ops::Range<usize> = 1..5;

/// Suspension upgrades by their level
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suspension {
    Race = 3,
    Rally = 4,
    Drift = 5,
}

pub(crate) fn get<'a>(row: &'a Row, name: &str) -> Option<&'a Value> {
    row.iter().find(|c| c.0.eq_ignore_ascii_case(name)).map(|c| &c.1)
}
pub(crate) fn number(row: &Row, name: &str) -> Option<f64> {
    match get(row, name)? {
        Value::Integer(v) => Some(*v as f64),
        Value::Real(v) if v.is_finite() => Some(*v),
        _ => None,
    }
}
pub(crate) fn whole(row: &Row, name: &str) -> i64 {
    number(row, name).unwrap_or(0.0) as i64
}
/// Changes a value if the row has it.
pub(crate) fn set(row: &mut Row, name: &str, value: impl Into<Value>) {
    if let Some(cell) = row.iter_mut().find(|c| c.0.eq_ignore_ascii_case(name)) {
        cell.1 = value.into();
    }
}
fn round(value: f64) -> f64 {
    (value * 1e6).round() / 1e6
}

fn healthy(row: &Row, [low, high]: [&str; 2]) -> bool {
    matches!((number(row, low), number(row, high)), (Some(l), Some(h)) if l >= 0.0 && h > l)
}

/// Gives a suspension usable ranges for tuning. Its own defaults stay. `all` also replaces ranges that work.
fn tune(row: &mut Row, all: bool) -> Result<()> {
    for ([default, low, high], limits) in RATES.iter().zip(RATE_LIMITS) {
        let Some(value) = number(row, default).filter(|v| *v >= 0.0) else { return err(format!("The suspension has no usable {default}")) };
        let fits = healthy(row, [low, high]) && number(row, low).is_some_and(|l| l <= value) && number(row, high).is_some_and(|h| h >= value);
        if all || !fits {
            set(row, low, limits[0].min(value));
            set(row, high, limits[1].max(value));
        }
    }
    for (i, (names, values)) in PAIRS.iter().enumerate() {
        // Thresholds of off-road cars differ on purpose.
        if !healthy(row, *names) || all && i < 4 {
            set(row, names[0], values[0]);
            set(row, names[1], values[1]);
        }
    }
    Ok(())
}

impl Database {
    pub(crate) fn rows(&self, sql: &str, values: &[&dyn ToSql]) -> Result<Vec<Row>> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
        let read = |r: &rusqlite::Row| names.iter().enumerate().map(|(i, n)| Ok((n.clone(), r.get(i)?))).collect();
        Ok(statement.query_map(values, read)?.collect::<rusqlite::Result<_>>()?)
    }
    pub(crate) fn first(&self, table: &str, rest: &str, values: &[&dyn ToSql]) -> Result<Option<Row>> {
        self.row(&format!("SELECT * FROM main.{} WHERE {rest} LIMIT 1", q(table)), values)
    }
    pub(crate) fn count(&self, table: &str, rest: &str, values: &[&dyn ToSql]) -> Result<i64> {
        Ok(self.one(&format!("SELECT COUNT(*) FROM main.{} WHERE {rest}", q(table)), values)?.unwrap_or(0))
    }
    pub(crate) fn insert_row(&self, table: &str, row: &Row) -> Result<()> {
        let values: Vec<(&str, &dyn ToSql)> = row.iter().map(|(n, v)| (n.as_str(), v as &dyn ToSql)).collect();
        self.insert(table, &values)
    }
    /// Writes some columns of a row.
    fn update_row(&self, table: &str, key: &str, id: i64, row: &Row, columns: &[&str]) -> Result<()> {
        for name in columns {
            if let Some(value) = get(row, name).filter(|_| self.has(table, name)) {
                self.exec(&format!("UPDATE main.{} SET {}=? WHERE {key}=?", q(table), q(name)), &[value, &id])?;
            }
        }
        Ok(())
    }
    pub(crate) fn free(&self, table: &str, key: &str, range: std::ops::Range<i64>) -> Result<i64> {
        let used: BTreeSet<i64> =
            self.list(&format!("SELECT {key} FROM main.{} WHERE {key}>=? AND {key}<?", q(table)), &[&range.start, &range.end])?.into_iter().collect();
        range.clone().find(|i| !used.contains(i)).ok_or_else(|| Error(format!("No free number is left in {table} for this car")))
    }
    /// The preferred number of a car's upgrade, or the next free one
    fn upgrade_id(&self, table: &str, car: i64, level: i64) -> Result<i64> {
        let id = car * 1000 + level;
        if self.count(table, "Id=?", &[&id])? == 0 { Ok(id) } else { self.next_id(table, car) }
    }

    // ------------------------------------------------------------ tires

    /// Replaces the tires with those of a car that has whitewalls. Returns the number of choices.
    pub fn add_whitewalls(&mut self, car: i64) -> Result<usize> {
        let find = |name: &str| self.first(TIRES, "TireModelName=? ORDER BY Id", &[&name]);
        let (donor, native) = match find("Vintage_WhiteWall")? {
            Some(row) => (whole(&row, "Ordinal"), false),
            None => match find("whiteWall")? {
                Some(row) => (whole(&row, "Ordinal"), true),
                None => return err("No car in this database has whitewall tires"),
            },
        };
        let mut set_of_tires = self.rows(&format!("SELECT * FROM main.{TIRES} WHERE Ordinal=? ORDER BY Level,Id"), &[&donor])?;
        if !native {
            set_of_tires.truncate(13);
            for row in &mut set_of_tires {
                let stock = matches!(get(row, "TireModelName"), Some(Value::Text(t)) if t == "Sport");
                set(row, "IsStock", i64::from(stock));
            }
        }
        // Exactly one of them belongs to the factory.
        let stock = set_of_tires.iter().position(|r| whole(r, "IsStock") == 1).unwrap_or(0);
        let brand = if native { self.one::<i64>("SELECT TireBrandID FROM main.Data_Car WHERE Id=?", &[&donor])? } else { Some(4) };
        self.atomic(|db| {
            db.exec(&format!("DELETE FROM main.{TIRES} WHERE Ordinal=?"), &[&car])?;
            for (i, row) in set_of_tires.iter_mut().enumerate() {
                set(row, "Id", car * 1000 + i as i64);
                set(row, "Ordinal", car);
                set(row, "IsStock", i64::from(i == stock));
                set(row, "Price", if i == stock { 0i64 } else { 50 });
                db.insert_row(TIRES, row)?;
            }
            if db.has("Data_Car", "TireBrandID") {
                db.exec("UPDATE main.Data_Car SET TireBrandID=? WHERE Id=?", &[&brand, &car])?;
            }
            Ok(set_of_tires.len())
        })
    }

    /// Adds the tires of the Forza or Horizon Edition cars and keeps the others.
    pub fn add_edition_tires(&mut self, car: i64) -> Result<usize> {
        let edition = "(TireModelName GLOB '*_FE' OR lower(TireModelName) GLOB '*_horizonedition')";
        let sql = format!("SELECT Ordinal FROM main.{TIRES} WHERE {edition} GROUP BY Ordinal ORDER BY COUNT(*) DESC, Ordinal LIMIT 1");
        let Some(donor) = self.one::<i64>(&sql, &[])? else { return err("No car in this database has the tires of a Forza Edition") };
        let new = self.rows(&format!("SELECT * FROM main.{TIRES} WHERE Ordinal=? AND {edition} ORDER BY Level,Id"), &[&donor])?;
        self.atomic(|db| {
            db.exec(&format!("DELETE FROM main.{TIRES} WHERE Ordinal=? AND IsStock=0 AND {edition}"), &[&car])?;
            let mut without_stock = db.count(TIRES, "Ordinal=? AND IsStock=1", &[&car])? == 0;
            for mut row in new.iter().cloned() {
                let stock = std::mem::take(&mut without_stock);
                let id = db.next_id(TIRES, car)?;
                set(&mut row, "Id", id);
                set(&mut row, "Ordinal", car);
                set(&mut row, "IsStock", i64::from(stock));
                set(&mut row, "Price", if stock { 0i64 } else { 50 });
                db.insert_row(TIRES, &row)?;
            }
            Ok(new.len())
        })
    }

    // ------------------------------------------------------------ suspension

    fn donor(&self) -> Result<Option<i64>> {
        self.one("SELECT Id FROM main.Data_Car WHERE MediaName=? LIMIT 1", &[&DONOR])
    }

    /// Two copies of springs, front and rear, that belong to the car
    fn copy_springs(&self, car: i64, from: &Row, level: i64, change: impl Fn(&mut Row, bool) -> Result<()>) -> Result<[i64; 2]> {
        let mut ids = [0; 2];
        for (rear, column) in ["FrontSpringDamperPhysicsID", "RearSpringDamperPhysicsID"].iter().enumerate() {
            let Some(mut springs) = self.first(SPRINGS, &format!("{SPRING}=?"), &[&whole(from, column)])? else {
                return err("The springs of the suspension are missing in the database");
            };
            let start = car * 1000 + rear as i64 * 100;
            ids[rear] = self.free(SPRINGS, SPRING, start + level..start + 100)?;
            set(&mut springs, SPRING, ids[rear]);
            set(&mut springs, "Ordinal", car);
            change(&mut springs, rear == 1)?;
            self.insert_row(SPRINGS, &springs)?;
        }
        Ok(ids)
    }

    fn stock_suspension(&self, car: i64) -> Result<Row> {
        let find = |car: i64| self.first(SUSPENSION, "Ordinal=? AND IsStock=1 ORDER BY Id", &[&car]);
        if let Some(row) = find(car)? {
            return Ok(row);
        }
        let donor = match self.donor()? {
            Some(donor) => find(donor)?,
            None => None,
        };
        let Some(mut row) = donor else { return err("This car has no suspension to start from") };
        let [front, rear] = self.copy_springs(car, &row, 0, |_, _| Ok(()))?;
        let id = self.upgrade_id(SUSPENSION, car, 0)?;
        for (name, value) in [("Id", id), ("Ordinal", car), ("Price", 0), ("FrontSpringDamperPhysicsID", front), ("RearSpringDamperPhysicsID", rear)] {
            set(&mut row, name, value);
        }
        self.insert_row(SUSPENSION, &row)?;
        Ok(row)
    }

    /// The suspension upgrade of a level. If the car has none it is made from the one of the factory.
    fn suspension(&self, car: i64, kind: Suspension) -> Result<Row> {
        let level = kind as i64;
        let find = || self.first(SUSPENSION, "Ordinal=? AND Level=? AND IsStock=0 ORDER BY Id", &[&car, &level]);
        if let Some(row) = find()? {
            return Ok(row);
        }
        let mut row = self.stock_suspension(car)?;
        let types = match kind {
            Suspension::Race => [125i64, 126],
            Suspension::Rally => [302, 303],
            Suspension::Drift => [701, 702],
        };
        let rally = kind == Suspension::Rally;
        let [front, rear] = self.copy_springs(car, &row, level, |springs, rear| {
            set(springs, "SuspensionPhysicsTypeID", types[usize::from(rear)]);
            set(springs, "UseBlowOffDamper", i64::from(rally));
            if rally { Ok(()) } else { tune(springs, true) }
        })?;
        let id = self.upgrade_id(SUSPENSION, car, level)?;
        for (name, value) in [
            ("Id", id), ("Level", level), ("ManufacturerID", 206), ("Price", 2050), ("IsStock", 0), ("FrontSpringDamperPhysicsID", front),
            ("RearSpringDamperPhysicsID", rear), ("PreloadAndDroopDamperID", i64::from(rally)),
        ] {
            set(&mut row, name, value);
        }
        set(&mut row, "MassDiff", 0.0);
        let steering = match kind {
            Suspension::Race => Some((37.0, 29.0, 5i64)),
            Suspension::Drift => Some((50.0, 50.0, 1)),
            Suspension::Rally => None,
        };
        if let Some((angle, filtered, profile)) = steering {
            set(&mut row, "SteerMaxAngle", angle);
            set(&mut row, "SteerMaxAngleFiltered", filtered);
            set(&mut row, "SteeringSettingsProfileID", profile);
        }
        self.insert_row(SUSPENSION, &row)?;
        Ok(row)
    }

    /// Lets the rally suspension go 20 inches higher than the one of the factory. Returns the heights in metres.
    pub fn lift(&mut self, car: i64) -> Result<[f64; 2]> {
        self.atomic(|db| {
            let stock = db.stock_suspension(car)?;
            let rally = db.suspension(car, Suspension::Rally)?;
            let mut heights = [0.0; 2];
            for (height, column) in heights.iter_mut().zip(["FrontSpringDamperPhysicsID", "RearSpringDamperPhysicsID"]) {
                let sql = format!("SELECT MaxRideHeight FROM main.{SPRINGS} WHERE {SPRING}=?");
                *height = round(db.one::<f64>(&sql, &[&whole(&stock, column)])?.unwrap_or(0.0) + 0.508);
                let id = db.own_springs(car, &rally, column)?;
                db.exec(&format!("UPDATE main.{SPRINGS} SET MaxRideHeight=? WHERE {SPRING}=?"), &[height, &id])?;
            }
            Ok(heights)
        })
    }

    /// Springs other cars use as well are copied before they change.
    fn own_springs(&self, car: i64, upgrade: &Row, column: &str) -> Result<i64> {
        let id = whole(upgrade, column);
        let Some(mut springs) = self.first(SPRINGS, &format!("{SPRING}=?"), &[&id])? else {
            return err("The springs of the suspension are missing in the database");
        };
        let sql = format!("SELECT SUM((FrontSpringDamperPhysicsID=?1)+(RearSpringDamperPhysicsID=?1)) FROM main.{SUSPENSION}");
        if self.one::<i64>(&sql, &[&id])? == Some(1) && whole(&springs, "Ordinal") == car {
            return Ok(id);
        }
        let start = car * 1000 + if column.starts_with("Rear") { 100 } else { 0 };
        let own = self.free(SPRINGS, SPRING, start + whole(upgrade, "Level")..start + 100)?;
        set(&mut springs, SPRING, own);
        set(&mut springs, "Ordinal", car);
        self.insert_row(SPRINGS, &springs)?;
        self.exec(&format!("UPDATE main.{SUSPENSION} SET {column}=? WHERE Id=?"), &[&own, &whole(upgrade, "Id")])?;
        Ok(own)
    }

    /// Ranges for tuning that FH2 itself has for a race suspension: those of the car, or what most cars have
    fn native_ranges(&self, car: i64, rear: bool) -> Result<Row> {
        let schema = if self.has_reference { "stockref" } else { "main" };
        let link = if rear { "RearSpringDamperPhysicsID" } else { "FrontSpringDamperPhysicsID" };
        let names: Vec<String> = RATES.iter().flat_map(|r| [r[1], r[2]]).map(|n| format!("p.{n}")).collect();
        let valid: Vec<String> = RATES.iter().map(|r| format!("p.{0}>=0 AND p.{1}>p.{0}", r[1], r[2])).collect();
        let list = names.join(",");
        let from = format!("SELECT {list} FROM {schema}.{SUSPENSION} u JOIN {schema}.{SPRINGS} p ON p.{SPRING}=u.{link} WHERE u.Level=3 AND {}", valid.join(" AND "));
        let own = self.row(&format!("{from} AND u.Ordinal=? ORDER BY u.Id LIMIT 1"), &[&car])?;
        match own {
            Some(row) => Ok(row),
            None => self.row(&format!("{from} GROUP BY {list} ORDER BY COUNT(*) DESC, MIN(u.Id) LIMIT 1"), &[])?.ok_or_else(|| Error("No car has a usable race suspension".into())),
        }
    }

    /// FH2 has no drift suspension: the car gets a further race suspension with its own geometry that goes down to the ground.
    /// The steering belongs to the car there. Without an angle it is the one of the factory again.
    fn early_drift(&mut self, car: i64, angle: Option<f64>) -> Result<()> {
        let part = car * 1000 + 905;
        let links = ["FrontSpringDamperPhysicsID", "RearSpringDamperPhysicsID"];
        let fit = |db: &Self, springs: &mut Row, rear: bool, all: bool| -> Result<()> {
            let native = db.native_ranges(car, rear)?;
            for [default, low, high] in RATES {
                let Some(value) = number(springs, default) else { return err(format!("The suspension has no usable {default}")) };
                let fits = healthy(springs, [low, high]) && number(springs, low).is_some_and(|l| l <= value) && number(springs, high).is_some_and(|h| h >= value);
                if all || !fits {
                    set(springs, low, number(&native, low).unwrap_or(0.0).min(value));
                    set(springs, high, number(&native, high).unwrap_or(0.0).max(value));
                }
            }
            set(springs, "MinRideHeight", 0.01);
            set(springs, "MaxCompressHeight", 0.005);
            Ok(())
        };
        match self.first(SUSPENSION, "Id=?", &[&part])? {
            None => {
                let mut row = self.stock_suspension(car)?;
                if self.count(SPRINGS, &format!("{SPRING} IN (?,?)"), &[&part, &(part + 1)])? > 0 {
                    return err("The numbers for the drift suspension are in use for this car");
                }
                for (rear, link) in links.iter().enumerate() {
                    let Some(mut springs) = self.first(SPRINGS, &format!("{SPRING}=?"), &[&whole(&row, link)])? else { return err("The springs of the suspension are missing in the database") };
                    let id = part + rear as i64;
                    set(&mut springs, SPRING, id);
                    set(&mut springs, "Ordinal", car);
                    fit(self, &mut springs, rear == 1, true)?;
                    self.insert_row(SPRINGS, &springs)?;
                    set(&mut row, link, id);
                }
                for (name, value) in [("Id", part), ("Ordinal", car), ("Level", 3), ("IsStock", 0), ("Price", 2050)] {
                    set(&mut row, name, value);
                }
                self.insert_row(SUSPENSION, &row)?;
            }
            Some(row) => {
                let own = [("Ordinal", car), ("Level", 3), ("IsStock", 0), (links[0], part), (links[1], part + 1)].iter().all(|(n, v)| whole(&row, n) == *v);
                if !own {
                    return err("The number for the drift suspension belongs to another part of this car");
                }
                for rear in 0..2 {
                    let id = part + rear;
                    let Some(mut springs) = self.first(SPRINGS, &format!("{SPRING}=?"), &[&id])? else { return err("The springs of the suspension are missing in the database") };
                    fit(self, &mut springs, rear == 1, false)?;
                    let names: Vec<&str> = RATES.iter().flat_map(|r| [r[1], r[2]]).chain(["MinRideHeight", "MaxCompressHeight"]).collect();
                    self.update_row(SPRINGS, SPRING, id, &springs, &names)?;
                }
            }
        }
        let steer = "UPDATE main.Data_Car SET SteerMaxAngle=?, SteerMaxAngleFiltered=? WHERE Id=?";
        let stock = if self.has_reference { self.row("SELECT SteerMaxAngle, SteerMaxAngleFiltered FROM stockref.Data_Car WHERE Id=?", &[&car])? } else { None };
        match (angle, stock) {
            (Some(angle), _) => drop(self.exec(steer, &[&angle, &angle, &car])?),
            (None, Some(row)) => drop(self.exec(steer, &[&row[0].1, &row[1].1, &car])?),
            (None, None) => {}
        }
        Ok(())
    }

    /// Lets the race or drift suspension go down to the ground. The steering angle in degrees is for drifting.
    pub fn remove_height_limit(&mut self, car: i64, kind: Suspension, angle: Option<f64>) -> Result<()> {
        if angle.is_some_and(|a| !(1.0..=90.0).contains(&a)) {
            return err("The steering angle must be between 1 and 90 degrees");
        }
        if kind == Suspension::Drift && !self.has(SUSPENSION, "SteerMaxAngle") && self.has("Data_Car", "SteerMaxAngle") {
            return self.atomic(|db| db.early_drift(car, angle));
        }
        self.atomic(|db| {
            let upgrade = db.suspension(car, kind)?;
            for column in ["FrontSpringDamperPhysicsID", "RearSpringDamperPhysicsID"] {
                let id = db.own_springs(car, &upgrade, column)?;
                if let Some(mut springs) = db.first(SPRINGS, &format!("{SPRING}=?"), &[&id])? {
                    tune(&mut springs, false)?;
                    set(&mut springs, "MinRideHeight", 0.01);
                    set(&mut springs, "MaxCompressHeight", 0.005);
                    let mut names: Vec<&str> = RATES.iter().flatten().copied().chain(PAIRS.iter().flat_map(|p| p.0)).collect();
                    names.extend(["MinRideHeight", "MaxCompressHeight"]);
                    db.update_row(SPRINGS, SPRING, id, &springs, &names)?;
                }
            }
            if let Some(angle) = angle.filter(|_| kind == Suspension::Drift) {
                let sql = format!("UPDATE main.{SUSPENSION} SET SteerMaxAngle=?1, SteerMaxAngleFiltered=?1 WHERE Id=?2");
                db.exec(&sql, &[&angle, &whole(&upgrade, "Id")])?;
            }
            Ok(())
        })
    }

    // ------------------------------------------------------------ handling

    /// The database has everything the improved handling needs; only FH6 does.
    pub fn can_improve_handling(&self) -> bool {
        self.has(GRIP, "PartId")
            && HANDLING.iter().chain(&SCALARS).all(|c| self.has("Data_Car", c))
            && LOADED.iter().chain(&SPRING_REST).all(|c| self.has(SPRINGS, c))
            && self.donor().is_ok_and(|d| d.is_some())
    }

    /// A race bar for the front or rear, made from the stock one
    fn anti_roll_bar(&self, car: i64, donor: i64, rear: bool) -> Result<()> {
        let table = if rear { "List_UpgradeAntiSwayRear" } else { "List_UpgradeAntiSwayFront" };
        let start = car * 1000 + if rear { 100 } else { 0 };
        let find = |car: i64| self.first(table, "Ordinal=? AND IsStock=1 ORDER BY Id", &[&car]);
        let copy = |row: &mut Row, level: i64, values: &[(&str, i64)]| -> Result<()> {
            let Some(mut bar) = self.first(BARS, &format!("{BAR}=?"), &[&whole(row, BAR)])? else { return err("An anti-roll bar is missing in the database") };
            let id = self.free(BARS, BAR, start + level..start + 100)?;
            set(&mut bar, BAR, id);
            set(&mut bar, "Ordinal", car);
            self.insert_row(BARS, &bar)?;
            let own = self.upgrade_id(table, car, level)?;
            for (name, value) in [("Id", own), ("Ordinal", car), (BAR, id)].iter().chain(values) {
                set(row, name, *value);
            }
            self.insert_row(table, row)
        };
        let mut stock = match find(car)? {
            Some(row) => row,
            None => {
                let Some(mut row) = find(donor)? else { return Ok(()) };
                copy(&mut row, 0, &[("Price", 0)])?;
                row
            }
        };
        if self.count(table, "Ordinal=? AND Level=3 AND IsStock=0", &[&car])? > 0 {
            return Ok(());
        }
        set(&mut stock, "MassDiff", 0.0);
        copy(&mut stock, 3, &[("Level", 3), ("ManufacturerID", 206), ("Price", 1900), ("IsStock", 0)])
    }

    /// Race upgrades for chassis and weight, where a body has none
    fn body_upgrades(&self, body: i64) -> Result<()> {
        for (table, column, price) in [(CHASSIS, "CarbodyId", 2100i64), (WEIGHT, "CarBodyId", 2350)] {
            if self.count(table, &format!("{column}=? AND IsStock=0"), &[&body])? > 0 {
                continue;
            }
            let Some(mut row) = self.first(table, &format!("{column}=? AND IsStock=1 ORDER BY Id"), &[&body])? else { continue };
            let start = block(body);
            let id = self.free(table, "Id", start + 3..start + 100)?;
            for (name, value) in [("Id", id), ("Level", 3), ("ManufacturerID", 206), ("Price", price), ("IsStock", 0), ("RequiresGraphics", 0)] {
                set(&mut row, name, value);
            }
            if table == WEIGHT {
                let mass = number(&row, "Mass").unwrap_or(0.0);
                set(&mut row, "Mass", round(mass * 0.8));
            } else {
                set(&mut row, "MassDiff", 0.0);
                set(&mut row, "WeightDistDiff", 0.0);
            }
            self.insert_row(table, &row)?;
        }
        Ok(())
    }

    /// Race handling for any car: grip, springs, bars, downforce and a low center of mass, scaled to its weight.
    pub fn improve_handling(&mut self, car: i64) -> Result<()> {
        if !self.can_improve_handling() {
            return err("This needs the database of FH6 with the car LOT_00_ExigeWTA_18");
        }
        let donor = self.donor()?.unwrap_or(0);
        if donor == car {
            return err("This is the car the handling comes from");
        }
        self.atomic(|db| {
            for kind in [Suspension::Race, Suspension::Rally, Suspension::Drift] {
                db.suspension(car, kind)?;
            }
            db.anti_roll_bar(car, donor, false)?;
            db.anti_roll_bar(car, donor, true)?;
            if db.count(TIRES, "Ordinal=?", &[&car])? == 0
                && let Some(mut tires) = db.first(TIRES, "Ordinal=? AND IsStock=1 ORDER BY Id", &[&donor])?
            {
                let id = db.upgrade_id(TIRES, car, 0)?;
                [("Id", id), ("Ordinal", car), ("Price", 0)].iter().for_each(|(n, v)| set(&mut tires, n, *v));
                db.insert_row(TIRES, &tires)?;
            }
            let bodies = db.bodies(car)?;
            bodies.iter().try_for_each(|b| db.body_upgrades(*b))?;

            // The car itself
            let Some(mut data) = db.first("Data_Car", "Id=?", &[&donor])? else { return err("The donor car is missing") };
            let factor = |row: &mut Row, name: &str, by: f64, most: f64| {
                let value = number(row, name).unwrap_or(0.0);
                set(row, name, round(value * by).min(most));
            };
            SCALARS.iter().for_each(|name| set(&mut data, name, 2.0));
            for name in ["BodyAeroForwardDownforceFront", "BodyAeroForwardDownforceRear", "BodyAeroLateralDragFront", "BodyAeroLateralDragRear"] {
                factor(&mut data, name, AERO, f64::MAX);
            }
            factor(&mut data, "FrontDownforceClampKG", DOWNFORCE, f64::MAX);
            factor(&mut data, "RearDownforceClampKG", DOWNFORCE, f64::MAX);
            set(&mut data, "GameDownforceScale", DOWNFORCE);
            factor(&mut data, "SimLatGees60MPH", LATERAL, f64::MAX);
            factor(&mut data, "SimLatGees120MPH", LATERAL * AERO * DOWNFORCE, f64::MAX);
            set(&mut data, "HandlingRating", 10.0);
            factor(&mut data, "BrakingRating", LONGITUDINAL, 10.0);
            factor(&mut data, "Traction_Road", LATERAL, 1.0);
            db.update_row("Data_Car", "Id", car, &data, &HANDLING)?;
            db.update_row("Data_Car", "Id", car, &data, &SCALARS)?;
            let mass = |car: i64| db.one::<f64>("SELECT CurbWeight FROM main.Data_Car WHERE Id=?", &[&car]).map(|m| m.unwrap_or(1.0));
            let heavier = (mass(car)? / mass(donor)?.max(0.01)).clamp(0.25, 6.0);

            // Springs of every level
            let theirs = db.rows(&format!("SELECT * FROM main.{SUSPENSION} WHERE Ordinal=? ORDER BY IsStock DESC, Level"), &[&donor])?;
            for own in db.rows(&format!("SELECT * FROM main.{SUSPENSION} WHERE Ordinal=?"), &[&car])? {
                let Some(from) = theirs.iter().find(|t| whole(t, "Level") == whole(&own, "Level")).or_else(|| theirs.first()) else { break };
                for column in ["FrontSpringDamperPhysicsID", "RearSpringDamperPhysicsID"] {
                    let Some(mut springs) = db.first(SPRINGS, &format!("{SPRING}=?"), &[&whole(from, column)])? else { continue };
                    for name in LOADED {
                        let by = if name.contains("Spring") { STIFFER_SPRINGS } else { STIFFER_DAMPERS };
                        factor(&mut springs, name, by * heavier, f64::MAX);
                    }
                    let id = db.own_springs(car, &own, column)?;
                    db.update_row(SPRINGS, SPRING, id, &springs, &LOADED)?;
                    db.update_row(SPRINGS, SPRING, id, &springs, &SPRING_REST)?;
                }
            }
            for table in ["List_UpgradeAntiSwayFront", "List_UpgradeAntiSwayRear"] {
                let sql = format!("SELECT {BAR} FROM main.{table} WHERE Ordinal=?");
                let Some(from) = db.one::<i64>(&format!("{sql} AND IsStock=1"), &[&donor])? else { continue };
                let Some(mut bar) = db.first(BARS, &format!("{BAR}=?"), &[&from])? else { continue };
                let stiffness = ["DefSwaybarStiffness", "MinSwaybarStiffness", "MaxSwaybarStiffness", "BeamStiffness"];
                stiffness.iter().for_each(|name| factor(&mut bar, name, heavier * STIFFER_BARS, f64::MAX));
                for id in db.list::<i64>(&sql, &[&car])? {
                    db.update_row(BARS, BAR, id, &bar, &stiffness)?;
                    db.update_row(BARS, BAR, id, &bar, &["SwaybarDamping"])?;
                }
            }

            // Weight, chassis and tires
            let body = db.bodies(donor)?.first().copied().unwrap_or(donor * 1000);
            if let Some(mut weight) = db.first(WEIGHT, "CarBodyId=? AND IsStock=1", &[&body])? {
                let height = number(&weight, "CMHeight").unwrap_or(0.0);
                set(&mut weight, "CMHeight", round(height * 0.7).max(0.2));
                for own in &bodies {
                    for id in db.list::<i64>(&format!("SELECT Id FROM main.{WEIGHT} WHERE CarBodyId=?"), &[own])? {
                        db.update_row(WEIGHT, "Id", id, &weight, &["CMHeight", "CMBackFront"])?;
                    }
                }
            }
            if let Some(mut chassis) = db.first(CHASSIS, "CarbodyId=? AND IsStock=1", &[&body])? {
                let friction = ["FrontLatFrictionScale", "RearLatFrictionScale", "FrontLongFrictionScale", "RearLongFrictionScale"];
                friction.iter().for_each(|name| set(&mut chassis, name, 1.05));
                for own in &bodies {
                    for id in db.list::<i64>(&format!("SELECT Id FROM main.{CHASSIS} WHERE CarbodyId=?"), &[own])? {
                        db.update_row(CHASSIS, "Id", id, &chassis, &friction)?;
                        db.update_row(CHASSIS, "Id", id, &chassis, &["CMHeightDiff"])?;
                    }
                }
            }
            let tires = db.first(TIRES, "Ordinal=? AND IsStock=1", &[&donor])?;
            // Rally, off-road, snow and drag tires stay as they are.
            for id in db.list::<i64>(&format!("SELECT Id FROM main.{TIRES} WHERE Ordinal=? AND Level NOT IN (5,7,8,9)"), &[&car])? {
                if let Some(tires) = &tires {
                    db.update_row(TIRES, "Id", id, tires, &["TireCompoundID", "FrontTirePressure", "RearTirePressure"])?;
                }
                db.exec(&format!("DELETE FROM main.{GRIP} WHERE PartId=?"), &[&id])?;
                db.insert(
                    GRIP,
                    &[
                        ("PartId", &id), ("FrontLatFrictionMult", &LATERAL), ("FrontLongFrictionMult", &LONGITUDINAL),
                        ("RearLatFrictionMult", &LATERAL), ("RearLongFrictionMult", &LONGITUDINAL),
                    ],
                )?;
            }
            Ok(())
        })
    }

    // ------------------------------------------------------------ widebody

    /// Adds a widebody kit made from the body of the factory. Returns the number of the new body.
    pub fn add_widebody(&mut self, car: i64) -> Result<i64> {
        let stock = car * 1000;
        // A car that was added later is only in the changed database.
        let origin = self.origin(car).unwrap_or("main");
        if self.one::<i64>(&format!("SELECT COUNT(*) FROM {origin}.List_UpgradeCarBody WHERE Ordinal=? AND IsStock=0"), &[&car])? != Some(0) {
            return err(if origin == "stockref" {
                "Cars with a widebody kit from the factory cannot get another one"
            } else {
                "This car already has a widebody kit. If a mod added it, choose an untouched database with Reference, then another one can be added"
            });
        }
        if self.count("List_UpgradeCarBody", "Ordinal=?1 AND IsStock=1 AND Id=?2 AND CarBodyID=?2", &[&car, &stock])? != 1
            || self.count("Data_CarBody", "Id=?", &[&stock])? != 1
        {
            return err("The body of this car is not stored as expected");
        }
        for (i, (table, column)) in BODY_TABLES.iter().enumerate() {
            if !self.has(table, column) {
                return err(format!("The table {table} is missing"));
            }
            let outside = self.count(table, &format!("{column}=?1 AND (Id<?1 OR Id>=?1+100)"), &[&stock])?;
            if outside > 0 || self.count(table, &format!("{column}=?"), &[&stock])? == 0 {
                return err(format!("{table} holds no usable parts of the factory for this car"));
            }
            if PANELS.contains(&i) && self.count(table, &format!("{column}=? AND IsStock=1"), &[&stock])? != 1 {
                return err(format!("{table} has no single part of the factory"));
            }
        }
        let mut found = None;
        for index in 1..10 {
            let (body, first) = (stock + index, stock + index * 100);
            let mut used = self.count("Data_CarBody", "Id=?", &[&body])?;
            for (table, column) in BODY_TABLES.iter().chain(&[("List_UpgradeCarBody", "CarBodyID")]) {
                used += self.count(table, &format!("{column}=?1 OR (Id>=?2 AND Id<?2+100)"), &[&body, &first])?;
            }
            if used == 0 {
                found = Some(index);
                break;
            }
        }
        let Some(index) = found else { return err("This car has no room for another kit") };
        let body = stock + index;
        self.atomic(|db| {
            for table in ["Data_CarBody", "Data_CarBody_DummyAxle"].into_iter().filter(|t| db.has(t, "Id")) {
                for mut row in db.rows(&format!("SELECT * FROM main.{table} WHERE Id=?"), &[&stock])? {
                    set(&mut row, "Id", body);
                    db.insert_row(table, &row)?;
                }
            }
            if let Some(mut kit) = db.first("List_UpgradeCarBody", "Id=?", &[&stock])? {
                for (name, value) in [("Id", stock + index * 100), ("CarBodyID", body), ("Level", 1), ("IsStock", 0), ("ManufacturerID", 492), ("Price", 5000)] {
                    set(&mut kit, name, value);
                }
                db.insert_row("List_UpgradeCarBody", &kit)?;
            }
            for (i, (table, column)) in BODY_TABLES.iter().enumerate() {
                let only = if PANELS.contains(&i) { " AND IsStock=1" } else { "" };
                for mut row in db.rows(&format!("SELECT * FROM main.{table} WHERE {column}=?{only} ORDER BY Id"), &[&stock])? {
                    let id = whole(&row, "Id") + index * 100;
                    set(&mut row, "Id", id);
                    set(&mut row, column, body);
                    db.insert_row(table, &row)?;
                }
            }
            Ok(body)
        })
    }

    /// Removes a kit that was added. Those of the factory stay.
    pub fn remove_widebody(&mut self, car: i64, body: i64) -> Result<()> {
        let origin = self.origin(car)?;
        let Some(kit) = self.one::<i64>("SELECT Id FROM main.List_UpgradeCarBody WHERE Ordinal=? AND CarBodyID=? AND IsStock=0", &[&car, &body])? else {
            return err("The body of the factory cannot be removed");
        };
        if self.one::<i64>(&format!("SELECT COUNT(*) FROM {origin}.List_UpgradeCarBody WHERE CarBodyID=? OR Id=?"), &[&body, &kit])? != Some(0) {
            return err(if origin == "stockref" {
                "This kit belongs to the game and cannot be removed"
            } else {
                "This kit was in the file when you opened it. To remove it, choose an untouched database with Reference, which shows that it is not one of the game"
            });
        }
        if self.has("UpgradePresetPackages", "CarBody") {
            let mut used = self.count("UpgradePresetPackages", "CarBody=?", &[&kit])?;
            for ((table, column), preset) in BODY_TABLES.iter().zip(PRESETS).filter(|(_, p)| self.has("UpgradePresetPackages", p)) {
                used += self.count("UpgradePresetPackages", &format!("{preset} IN (SELECT Id FROM main.{table} WHERE {column}=?)"), &[&body])?;
            }
            if used > 0 {
                return err("A ready-made tune uses this kit");
            }
        }
        self.atomic(|db| {
            for (table, column) in BODY_TABLES {
                db.exec(&format!("DELETE FROM main.{table} WHERE {column}=?"), &[&body])?;
            }
            db.exec("DELETE FROM main.List_UpgradeCarBody WHERE Id=?", &[&kit])?;
            for table in ["Data_CarBody", "Data_CarBody_DummyAxle"].into_iter().filter(|t| db.has(t, "Id")) {
                db.exec(&format!("DELETE FROM main.{table} WHERE Id=?"), &[&body])?;
            }
            // In FH6 these numbers are not those of bodies, so what was there before the kit stays.
            if db.has("CarPartPositions", "Id") {
                db.exec(&format!("DELETE FROM main.CarPartPositions WHERE Id=?1 AND NOT EXISTS (SELECT 1 FROM {origin}.CarPartPositions s WHERE s.Id=?1)"), &[&body])?;
            }
            Ok(())
        })
    }
}

/// First number of the parts of a body
pub(crate) fn block(body: i64) -> i64 {
    let car = body / 1000 * 1000;
    car + (body - car) * 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuning_ranges_are_repaired_around_the_own_values() {
        let names = RATES.iter().flatten().copied().chain(PAIRS.iter().flat_map(|p| p.0));
        let mut row: Row = names.map(|n| (n.to_owned(), Value::Real(0.0))).collect();
        set(&mut row, "DefSpringRate", 250.0);
        set(&mut row, "DampenBumpHighVelocityThreshold", 0.4);
        set(&mut row, "DampenBumpSuperHighVelocityThreshold", 2.0);
        tune(&mut row, false).unwrap();
        assert_eq!((number(&row, "MinSpringRate"), number(&row, "MaxSpringRate")), (Some(40.0), Some(250.0)));
        assert_eq!(number(&row, "MinDampenBumpRate"), Some(0.0));
        assert_eq!(number(&row, "DampenBumpHighVelocityThreshold"), Some(0.4));
        assert!(PAIRS.iter().all(|p| healthy(&row, p.0)));
        assert_eq!((block(4_144_001), block(4_144_000)), (4_144_100, 4_144_000));
    }
}
