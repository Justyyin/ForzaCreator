//! Changes to single cars: price, engines, motors, drivetrain and the choice of wheels and tires.

use crate::{Database, Error, Result, err, q};
use rusqlite::{ToSql, types::Value};
use std::collections::BTreeSet;

/// Electric cars have this engine type and no displacement.
const ELECTRIC: &str = "EngineConfigID=6 AND Displacement=0";
const SPEC: [&str; 6] = ["PowertrainID", "NumGears", "EngineConfigID", "CylinderID", "AspirationTypeId", "Displacement"];

#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    pub id: i64,
    /// File name such as TOY_2000GT_69
    pub media: String,
    pub year: i64,
    pub electric: bool,
    pub autoshow: bool,
    pub price: i64,
    pub engine: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Engine {
    pub id: i64,
    pub media: String,
    pub name: String,
    pub power: f64,
    /// Such as V8 or I4
    pub kind: String,
}

/// Values of the wheel and tire choices that can be bought for a car
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fitment {
    /// Inches
    pub rims_front: Vec<f64>,
    pub rims_rear: Vec<f64>,
    /// Millimetres
    pub width_front: Vec<f64>,
    pub width_rear: Vec<f64>,
    pub profile_front: Vec<f64>,
    pub profile_rear: Vec<f64>,
    /// Millimetres on each side
    pub track_front: Vec<f64>,
    pub track_rear: Vec<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Power {
    pub engine: Option<i64>,
    pub motor: Option<i64>,
    pub redline: Option<f64>,
    pub engine_mass: Option<f64>,
    pub boost_drop: Option<f64>,
    pub weight_balance: Option<f64>,
    pub motor_torque: Option<f64>,
}

#[derive(Clone, Copy)]
pub(crate) struct Choice {
    pub table: &'static str,
    pub column: &'static str,
    /// Belongs to the body instead of the car
    pub body: bool,
    /// Database value for one unit in the window
    unit: f64,
}

pub(crate) const CHOICES: [Choice; 8] = [
    Choice { table: "List_UpgradeRimSizeFront", column: "FrontWheelDiameter", body: false, unit: 1.0 },
    Choice { table: "List_UpgradeRimSizeRear", column: "RearWheelDiameter", body: false, unit: 1.0 },
    Choice { table: "List_UpgradeCarBodyTireWidthFront", column: "FrontTireWidth", body: true, unit: 1.0 },
    Choice { table: "List_UpgradeCarBodyTireWidthRear", column: "RearTireWidth", body: true, unit: 1.0 },
    Choice { table: "List_UpgradeCarBodyTireAspectRatioFront", column: "FrontTireAspectRatioOffset", body: true, unit: 1.0 },
    Choice { table: "List_UpgradeCarBodyTireAspectRatioRear", column: "RearTireAspectRatioOffset", body: true, unit: 1.0 },
    // Both sides together, in metres
    Choice { table: "List_UpgradeCarBodyTrackSpacingFront", column: "Spacing", body: true, unit: 0.002 },
    Choice { table: "List_UpgradeCarBodyTrackSpacingRear", column: "Spacing", body: true, unit: 0.002 },
];

impl Fitment {
    pub fn lists(&mut self) -> [&mut Vec<f64>; 8] {
        [
            &mut self.rims_front, &mut self.rims_rear, &mut self.width_front, &mut self.width_rear, &mut self.profile_front,
            &mut self.profile_rear, &mut self.track_front, &mut self.track_rear,
        ]
    }
}

const TURBOS: [&str; 6] = [
    "List_UpgradeEngineTurboSingle", "List_UpgradeEngineTurboTwin", "List_UpgradeEngineTurboQuad", "List_UpgradeEngineTurboTriple",
    "List_UpgradeEngineCSC", "List_UpgradeEngineDSC",
];

impl Database {
    pub fn cars(&self) -> Result<Vec<Car>> {
        let shown = if self.has("Data_Car", "NotAvailableInAutoshow") { "COALESCE(c.NotAvailableInAutoshow,0)" } else { "0" };
        let sql = format!(
            "SELECT c.Id, COALESCE(c.MediaName,''), COALESCE(c.Year,0), c.{ELECTRIC}, {shown}, COALESCE(c.BaseCost,0),
             COALESCE((SELECT COALESCE(NULLIF(e.EngineName,''),e.MediaName) FROM main.List_UpgradeEngine u
             JOIN main.Data_Engine e ON e.EngineID=u.EngineID WHERE u.Ordinal=c.Id AND u.IsStock=1 LIMIT 1),'')
             FROM main.Data_Car c ORDER BY c.MediaName COLLATE NOCASE"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let read = |r: &rusqlite::Row| {
            Ok(Car {
                id: r.get(0)?,
                media: r.get(1)?,
                year: r.get(2)?,
                electric: r.get::<_, Option<bool>>(3)?.unwrap_or(false),
                autoshow: r.get::<_, i64>(4)? == 0,
                price: r.get(5)?,
                engine: r.get(6)?,
            })
        };
        Ok(statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn engines(&self) -> Result<Vec<Engine>> {
        let mut statement = self.connection.prepare(
            "SELECT e.EngineID, COALESCE(e.MediaName,''), COALESCE(e.EngineName,''), COALESCE(e.EngineGraphingMaxPower,0),
             COALESCE(c.EngineConfig,'') || COALESCE(e.CylinderID,'') FROM main.Data_Engine e
             LEFT JOIN main.List_EngineConfig c ON c.ConfigID=e.ConfigID ORDER BY e.MediaName COLLATE NOCASE",
        )?;
        let read = |r: &rusqlite::Row| Ok(Engine { id: r.get(0)?, media: r.get(1)?, name: r.get(2)?, power: r.get(3)?, kind: r.get(4)? });
        Ok(statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn motors(&self) -> Result<Vec<Engine>> {
        if !self.has("Data_Motor", "MotorID") {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT MotorID, COALESCE(MediaName,''), COALESCE(MotorName,''), COALESCE(MotorGraphingMaxPower,0) FROM main.Data_Motor
             ORDER BY MotorGraphingMaxPower DESC",
        )?;
        let read = |r: &rusqlite::Row| Ok(Engine { id: r.get(0)?, media: r.get(1)?, name: r.get(2)?, power: r.get(3)?, kind: "Electric".into() });
        Ok(statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Engines or motors of a car: identifier and whether it is the one from the factory
    pub fn fitted(&self, car: i64, motors: bool) -> Result<Vec<(i64, bool)>> {
        let (table, column) = if motors { ("List_UpgradeMotor", "MotorID") } else { ("List_UpgradeEngine", "EngineID") };
        if !self.has(table, column) {
            return Ok(Vec::new());
        }
        let sql = format!("SELECT {column}, IsStock=1 FROM main.{table} WHERE Ordinal=? ORDER BY IsStock DESC, Level");
        let mut statement = self.connection.prepare(&sql)?;
        Ok(statement.query_map([car], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    fn is_electric(&self, car: i64) -> Result<bool> {
        Ok(self.one::<i64>(&format!("SELECT COUNT(*) FROM main.Data_Car WHERE Id=? AND {ELECTRIC}"), &[&car])?.unwrap_or(0) > 0)
    }

    pub fn set_autoshow(&mut self, cars: &[i64], available: bool) -> Result<()> {
        self.atomic(|db| {
            for car in cars {
                db.exec("UPDATE main.Data_Car SET NotAvailableInAutoshow=? WHERE Id=?", &[&!available, car])?;
            }
            Ok(())
        })
    }

    /// Price for some cars, or for all of them
    pub fn set_price(&mut self, cars: Option<&[i64]>, price: i64) -> Result<usize> {
        self.atomic(|db| match cars {
            None => db.exec("UPDATE main.Data_Car SET BaseCost=?", &[&price]),
            Some(cars) => cars.iter().map(|c| db.exec("UPDATE main.Data_Car SET BaseCost=? WHERE Id=?", &[&price, c])).sum(),
        })
    }

    /// Next free number in the thousand that belongs to a car
    pub(crate) fn next_id(&self, table: &str, car: i64) -> Result<i64> {
        let (first, last) = (car * 1000, car * 1000 + 1000);
        let used: BTreeSet<i64> =
            self.list(&format!("SELECT Id FROM main.{} WHERE Id>=? AND Id<?", q(table)), &[&first, &last])?.into_iter().collect();
        let after = used.last().map_or(first + 1, |l| l + 1);
        let free = if after < last { Some(after) } else { (first..last).find(|i| !used.contains(i)) };
        free.ok_or_else(|| Error(format!("This car has no free number left in {table}")))
    }

    fn next_level(&self, table: &str, car: i64) -> Result<i64> {
        Ok(self.one::<i64>(&format!("SELECT MAX(Level) FROM main.{} WHERE Ordinal=?", q(table)), &[&car])?.unwrap_or(0) + 1)
    }

    fn link(&self, car: i64, motor: bool, id: i64, stock: bool) -> Result<()> {
        let (table, column) = if motor { ("List_UpgradeMotor", "MotorID") } else { ("List_UpgradeEngine", "EngineID") };
        let maker = self.one::<i64>(&format!("SELECT ManufacturerID FROM main.{table} WHERE {column}=? AND IsStock=1 LIMIT 1"), &[&id])?.unwrap_or(0);
        let number = self.next_id(table, car)?;
        let (level, price) = if stock { (0, 0) } else { (self.next_level(table, car)?, 50) };
        let values: [(&str, &dyn ToSql); 12] = [
            ("Id", &number), ("Ordinal", &car), ("Level", &level), (column, &id), ("IsStock", &stock), ("ManufacturerID", &maker),
            ("Price", &price), ("MassDiff", &0.0), ("WeightDistDiff", &0.0), ("DragScale", &1.0), ("WindInstabilityScale", &1.0), ("releaseOrder", &0),
        ];
        self.insert(table, &values)
    }

    /// Offers engines or motors as a swap. Returns how many are new.
    pub fn add_swaps(&mut self, car: i64, motors: bool, ids: &[i64]) -> Result<usize> {
        if self.is_electric(car)? != motors {
            return err(if motors { "Convert this car to electric before adding motors" } else { "Give this electric car a stock combustion engine first" });
        }
        let known: BTreeSet<i64> = self.fitted(car, motors)?.into_iter().map(|e| e.0).collect();
        self.atomic(|db| {
            let new: Vec<_> = ids.iter().filter(|i| !known.contains(i)).collect();
            new.iter().try_for_each(|id| db.link(car, motors, **id, false))?;
            Ok(new.len())
        })
    }

    pub fn remove_swap(&mut self, car: i64, motor: bool, id: i64) -> Result<()> {
        let (table, column) = if motor { ("List_UpgradeMotor", "MotorID") } else { ("List_UpgradeEngine", "EngineID") };
        self.atomic(|db| match db.exec(&format!("DELETE FROM main.{table} WHERE Ordinal=? AND {column}=? AND IsStock=0"), &[&car, &id])? {
            0 => err("The engine from the factory cannot be removed; set another one instead"),
            _ => Ok(()),
        })
    }

    fn copy_spec(&self, car: i64, donor: &[(String, Value)]) -> Result<()> {
        for name in SPEC {
            if let Some((_, value)) = donor.iter().find(|d| d.0 == name) {
                self.exec(&format!("UPDATE main.Data_Car SET {name}=? WHERE Id=?"), &[value, &car])?;
            }
        }
        Ok(())
    }

    fn copy_drivetrain(&self, car: i64, donor: i64) -> Result<()> {
        for name in ["DrivetrainID", "PowertrainId", "ManufacturerId"] {
            let sql = format!("SELECT {name} FROM main.List_UpgradeDrivetrain WHERE Ordinal=? AND IsStock=1");
            if let Some(value) = self.one::<i64>(&sql, &[&donor])? {
                self.exec(&format!("UPDATE main.List_UpgradeDrivetrain SET {name}=? WHERE Ordinal=? AND IsStock=1"), &[&value, &car])?;
            }
        }
        Ok(())
    }

    /// Makes an engine the one from the factory. Electric cars become combustion cars.
    pub fn set_stock_engine(&mut self, car: i64, engine: i64) -> Result<String> {
        let was_electric = self.is_electric(car)?;
        let media: String = self.one("SELECT MediaName FROM main.Data_Car WHERE Id=?", &[&car])?.unwrap_or_default();
        let electric_before = self.drive(car, &media, was_electric)? != crate::extras::Drive::Combustion;
        let spec = SPEC.map(|s| format!("c.{s}")).join(",");
        let not_electric = "c.EngineConfigID<>6";
        let by_name = format!(
            "SELECT c.Id,{spec} FROM main.Data_Car c JOIN main.Data_Engine e ON e.MediaName=c.MediaName WHERE e.EngineID=? AND {not_electric} LIMIT 1"
        );
        let by_link = format!(
            "SELECT c.Id,{spec} FROM main.Data_Car c JOIN main.List_UpgradeEngine u ON u.Ordinal=c.Id
             WHERE u.EngineID=? AND u.IsStock=1 AND {not_electric} ORDER BY c.Id LIMIT 1"
        );
        let donor = match self.row(&by_name, &[&engine])? {
            Some(row) => Some(row),
            None => self.row(&by_link, &[&engine])?,
        };
        if was_electric && donor.is_none() {
            return err("No car comes with this engine, so an electric car cannot take over its technical data");
        }
        self.atomic(|db| {
            match &donor {
                Some(donor) => db.copy_spec(car, donor)?,
                None => {
                    db.exec(
                        "UPDATE main.Data_Car SET (EngineConfigID,CylinderID)=(SELECT ConfigID,CylinderID FROM main.Data_Engine WHERE EngineID=?) WHERE Id=?",
                        &[&engine, &car],
                    )?;
                }
            }
            db.exec("DELETE FROM main.List_UpgradeEngine WHERE Ordinal=? AND IsStock=1 AND EngineID<>?", &[&car, &engine])?;
            let own: Option<i64> =
                db.one("SELECT Id FROM main.List_UpgradeEngine WHERE Ordinal=? AND EngineID=? ORDER BY IsStock DESC,Id LIMIT 1", &[&car, &engine])?;
            match own {
                Some(id) => {
                    db.exec("UPDATE main.List_UpgradeEngine SET IsStock=1,Level=0,Price=0 WHERE Id=?", &[&id])?;
                }
                None => db.link(car, false, engine, true)?,
            }
            if db.has("List_UpgradeMotor", "Ordinal") {
                db.exec("DELETE FROM main.List_UpgradeMotor WHERE Ordinal=?", &[&car])?;
            }
            let from = donor.as_ref().and_then(|d| d.first()).and_then(|d| if let Value::Integer(id) = d.1 { Some(id) } else { None });
            // An electric car has one gear, in its other drivetrains as well.
            if !(electric_before && db.fit_gears(car, from.unwrap_or(0))?)
                && let Some(id) = from
            {
                db.copy_drivetrain(car, id)?;
            }
            Ok(if was_electric { "The car now has a combustion engine and a gearbox." } else { "The stock engine was changed." }.into())
        })
    }

    /// Turns a car into an electric one with this motor.
    pub fn convert_to_electric(&mut self, car: i64, motor: i64) -> Result<()> {
        let spec = SPEC.map(|s| format!("c.{s}")).join(",");
        let electric = "c.EngineConfigID=6 AND c.Displacement=0";
        let own = format!(
            "SELECT c.Id,{spec} FROM main.Data_Car c JOIN main.List_UpgradeMotor u ON u.Ordinal=c.Id
             WHERE u.MotorID=? AND u.IsStock=1 AND {electric} ORDER BY c.Id LIMIT 1"
        );
        let donor = match self.row(&own, &[&motor])? {
            Some(row) => Some(row),
            None => self.row(&format!("SELECT c.Id,{spec} FROM main.Data_Car c WHERE {electric} ORDER BY c.Id LIMIT 1"), &[])?,
        };
        let Some(donor) = donor else { return err("This database has no electric car to copy the technical data from") };
        self.atomic(|db| {
            db.copy_spec(car, &donor)?;
            db.exec("DELETE FROM main.List_UpgradeEngine WHERE Ordinal=?", &[&car])?;
            db.exec("DELETE FROM main.List_UpgradeMotor WHERE Ordinal=?", &[&car])?;
            db.link(car, true, motor, true)?;
            if let Some((_, Value::Integer(id))) = donor.first() {
                db.copy_drivetrain(car, *id)?;
            }
            Ok(())
        })
    }

    /// Offers rear- or front-wheel drive as an upgrade. The gearbox comes from a car that has it.
    pub fn add_drive(&mut self, car: i64, front: bool) -> Result<()> {
        // FH2 and FH5 have conversions for front, middle and rear engines.
        let native = "SELECT u.DrivetrainID, u.PowertrainId, u.ManufacturerId, u.MassDiff, u.WeightDistDiff FROM main.List_UpgradeDrivetrain u
                      JOIN main.Data_Drivetrain d ON d.DrivetrainID=u.DrivetrainID JOIN main.Powertrains p ON p.Id=u.PowertrainId
                      JOIN main.Data_Car c ON c.Id=? AND c.EnginePlacementID=p.EnginePlacementId
                      WHERE d.DrivetypeID=2 AND u.IsStock=0 ORDER BY (u.DrivetrainID=2170) DESC, u.Id LIMIT 1";
        let known = !front && !self.can_improve_handling() && self.has("Powertrains", "EnginePlacementId") && self.has("Data_Car", "EnginePlacementID");
        let fitting = if known { self.row(native, &[&car])? } else { None };
        // 2170 is the conversion the game itself uses in FH5 and FH6.
        let own = !front && self.one::<i64>("SELECT COUNT(*) FROM main.Data_Drivetrain WHERE DrivetrainID=2170", &[])?.unwrap_or(0) > 0;
        let (drivetrain, powertrain, maker, mass, balance) = if let Some(row) = &fitting {
            let real = |i: usize| crate::handling::number(row, &row[i].0).unwrap_or(0.0);
            (real(0) as i64, real(1) as i64, real(2) as i64, real(3), real(4))
        } else if own {
            (2170, 2, 492, -61.962_985, -0.02)
        } else {
            let sql = "SELECT u.DrivetrainID, u.PowertrainId, u.ManufacturerId FROM main.List_UpgradeDrivetrain u
                       JOIN main.Data_Drivetrain d ON d.DrivetrainID=u.DrivetrainID WHERE d.DrivetypeID=? AND u.IsStock=1 LIMIT 1";
            let Some(row) = self.row(sql, &[&if front { 1 } else { 2 }])? else { return err("No car in this database has such a drivetrain") };
            let number = |i: usize| if let Value::Integer(v) = row[i].1 { v } else { 0 };
            (number(0), number(1), number(2), 0.0, 0.0)
        };
        let there = self.one::<i64>("SELECT COUNT(*) FROM main.List_UpgradeDrivetrain WHERE Ordinal=? AND DrivetrainID=?", &[&car, &drivetrain])?;
        if there.unwrap_or(0) > 0 {
            return err("The car already has this drivetrain");
        }
        self.atomic(|db| {
            let table = "List_UpgradeDrivetrain";
            let (id, level) = (db.next_id(table, car)?, db.next_level(table, car)?);
            let values: [(&str, &dyn ToSql); 11] = [
                ("Id", &id), ("Ordinal", &car), ("DrivetrainID", &drivetrain), ("PowertrainId", &powertrain), ("MassDiff", &mass),
                ("WeightDistDiff", &balance), ("Level", &level), ("ManufacturerId", &maker), ("Price", &50), ("IsStock", &false), ("releaseOrder", &0),
            ];
            db.insert(table, &values)
        })
    }

    /// Bodies of a car, the one from the factory first
    pub fn bodies(&self, car: i64) -> Result<Vec<i64>> {
        self.list("SELECT CarBodyID FROM main.List_UpgradeCarBody WHERE Ordinal=? ORDER BY IsStock DESC, CarBodyID", &[&car])
    }

    pub fn fitment(&self, car: i64, body: i64) -> Result<Fitment> {
        let mut fitment = Fitment::default();
        for (list, c) in fitment.lists().into_iter().zip(CHOICES) {
            if !self.has(c.table, c.column) {
                continue;
            }
            let (owner, id) = if c.body { ("CarBodyId", body) } else { ("Ordinal", car) };
            let sql = format!("SELECT CAST({0} AS REAL) FROM main.{1} WHERE {owner}=? AND IsStock=0 ORDER BY {0}", c.column, c.table);
            // Spacing is stored in metres; a thousandth of a millimetre is precise enough to show.
            *list = self.list::<f64>(&sql, &[&id])?.into_iter().map(|v| (v / c.unit * 1000.0).round() / 1000.0).collect();
        }
        Ok(fitment)
    }

    /// Replaces the choices that differ. The values from the factory stay.
    pub fn set_fitment(&mut self, car: i64, body: i64, mut new: Fitment) -> Result<usize> {
        let mut old = self.fitment(car, body)?;
        self.atomic(|db| {
            let mut changed = 0;
            for ((values, before), c) in new.lists().into_iter().zip(old.lists()).zip(CHOICES) {
                values.retain(|v| v.is_finite());
                values.sort_by(f64::total_cmp);
                values.dedup();
                if values == before || !db.has(c.table, c.column) {
                    continue;
                }
                let positive = c.unit == 1.0 && !c.column.contains("Aspect");
                if positive && values.iter().any(|v| *v <= 0.0) {
                    return err("Rim sizes and tire widths have to be greater than zero");
                }
                db.write_choice(car, body, c, values)?;
                changed += 1;
            }
            Ok(changed)
        })
    }

    fn write_choice(&self, car: i64, body: i64, c: Choice, values: &[f64]) -> Result<()> {
        let (owner, id) = if c.body { ("CarBodyId", body) } else { ("Ordinal", car) };
        let (table, column) = (c.table, c.column);
        let stock: Option<f64> = self.one(&format!("SELECT CAST({column} AS REAL) FROM main.{table} WHERE {owner}=? AND IsStock=1 LIMIT 1"), &[&id])?;
        self.exec(&format!("DELETE FROM main.{table} WHERE {owner}=? AND IsStock=0"), &[&id])?;
        // Every body has a hundred numbers of its own: car, body, slot.
        let first = if c.body { body / 1000 * 1000 + body % 1000 * 100 } else { car * 1000 };
        let used: BTreeSet<i64> = self.list(&format!("SELECT Id FROM main.{table} WHERE Id>=? AND Id<?"), &[&first, &(first + 100)])?.into_iter().collect();
        let mut free = (first + 1..first + 100).filter(|i| !used.contains(i));
        for (slot, value) in values.iter().filter(|v| stock != Some(**v * c.unit)).enumerate() {
            let Some(number) = free.next() else { return err(format!("There is no room for more choices in {table}")) };
            let slot = slot as i64 + 1;
            let stored = if c.unit == 1.0 && !column.contains("Aspect") { Value::Integer(value.round() as i64) } else { Value::Real((value * c.unit * 1e6).round() / 1e6) };
            let level = if column.contains("Aspect") { 1 } else { slot.min(if c.body { 3 } else { 8 }) };
            let (price, mass) = if c.body { (100 * slot, 0.54 * slot as f64) } else { (50, 1.36 * (value - stock.unwrap_or(*value))) };
            let entries: [(&str, &dyn ToSql); 11] = [
                ("Id", &number), (owner, &id), ("Level", &level), ("IsStock", &false), (column, &stored), ("Price", &price), ("MassDiff", &mass),
                ("DragScale", &1.0), ("WindInstabilityScale", &1.0), ("RequiresGraphics", &0), ("releaseOrder", &0),
            ];
            self.insert(table, &entries)?;
        }
        Ok(())
    }

    /// Current values for the power settings of an engine or a motor
    pub fn power(&self, car: i64, engine: Option<i64>, motor: Option<i64>) -> Result<Power> {
        let mut power = Power { engine, motor, ..Power::default() };
        if let Some(e) = engine {
            power.redline = self.one("SELECT RedlineRPM FROM main.List_UpgradeEngineCamshaft WHERE EngineID=? ORDER BY Level DESC,Id DESC LIMIT 1", &[&e])?;
            power.engine_mass = self.one("SELECT \"EngineMass-kg\" FROM main.Data_Engine WHERE EngineID=?", &[&e])?;
            if let Some((_, _, scale)) = self.turbo(e)? {
                power.boost_drop = Some(scale);
            }
        }
        if let Some(m) = motor {
            power.motor_torque = self.one("SELECT MAX(TorqueScale) FROM main.List_UpgradeMotorParts WHERE MotorID=? AND IsStock=0", &[&m])?;
        }
        let balance = "SELECT CMBackFront FROM main.List_UpgradeCarBodyWeight WHERE Level=2 AND CarBodyId IN
                       (SELECT CarBodyID FROM main.List_UpgradeCarBody WHERE Ordinal=?) LIMIT 1";
        if self.has("List_UpgradeCarBodyWeight", "CMBackFront") {
            power.weight_balance = self.one(balance, &[&car])?;
        }
        Ok(power)
    }

    /// The largest turbo of an engine: table, row and its first drop-off scale
    fn turbo(&self, engine: i64) -> Result<Option<(&'static str, i64, f64)>> {
        let mut best: Option<(i64, &'static str, i64, f64)> = None;
        for table in TURBOS.into_iter().filter(|t| self.has(t, "TorqueDropOffScale0")) {
            let sql = format!("SELECT Id, Level, TorqueDropOffScale0 FROM main.{table} WHERE EngineID=? AND IsStock=0 ORDER BY Level DESC, Id DESC LIMIT 1");
            if let Some(row) = self.row(&sql, &[&engine])?
                && let (Value::Integer(id), Value::Integer(level), Value::Real(scale)) = (&row[0].1, &row[1].1, &row[2].1)
                && best.is_none_or(|b| *level > b.0)
            {
                best = Some((*level, table, *id, *scale));
            }
        }
        Ok(best.map(|b| (b.1, b.2, b.3)))
    }

    /// Writes the values that are set. Engines and motors are shared by all cars that use them.
    pub fn set_power(&mut self, car: i64, power: &Power) -> Result<()> {
        let old = self.power(car, power.engine, power.motor)?;
        let differs = |a: Option<f64>, b: Option<f64>| a.filter(|v| b != Some(*v));
        self.atomic(|db| {
            if let Some(e) = power.engine {
                if let Some(rpm) = differs(power.redline, old.redline) {
                    if rpm <= 0.0 {
                        return err("The redline has to be greater than zero");
                    }
                    // Past the end of the torque curve there is no torque.
                    db.exec("UPDATE main.List_UpgradeEngineCamshaft SET RedlineRPM=MIN(?,COALESCE(TorqueCurveMaxRPM,?)) WHERE EngineID=?", &[&rpm, &rpm, &e])?;
                }
                if let Some(mass) = differs(power.engine_mass, old.engine_mass) {
                    if mass <= 0.0 {
                        return err("The engine has to weigh something");
                    }
                    db.exec("UPDATE main.Data_Engine SET \"EngineMass-kg\"=? WHERE EngineID=?", &[&mass, &e])?;
                }
                if let (Some(scale), Some((table, id, before))) = (differs(power.boost_drop, old.boost_drop), db.turbo(e)?) {
                    let ratio = if before.abs() > 1e-9 { scale / before } else { 1.0 };
                    let sql = format!("UPDATE main.{table} SET TorqueDropOffScale0=?, TorqueDropOffScale1=TorqueDropOffScale1*? WHERE Id=?");
                    db.exec(&sql, &[&scale, &ratio, &id])?;
                }
            }
            if let (Some(m), Some(torque)) = (power.motor, differs(power.motor_torque, old.motor_torque)) {
                let parts: Vec<i64> = db.list("SELECT Id FROM main.List_UpgradeMotorParts WHERE MotorID=? AND IsStock=0 ORDER BY Level,Id", &[&m])?;
                for (i, part) in parts.iter().enumerate() {
                    let scale = 1.0 + (torque - 1.0) * (i + 1) as f64 / parts.len() as f64;
                    db.exec("UPDATE main.List_UpgradeMotorParts SET TorqueScale=? WHERE Id=?", &[&((scale * 1e6).round() / 1e6), part])?;
                }
            }
            if let Some(balance) = differs(power.weight_balance, old.weight_balance) {
                if !(0.05..=0.95).contains(&balance) {
                    return err("The weight distribution lies between 0.05 and 0.95");
                }
                db.exec(
                    "UPDATE main.List_UpgradeCarBodyWeight SET CMBackFront=? WHERE Level=2 AND CarBodyId IN
                     (SELECT CarBodyID FROM main.List_UpgradeCarBody WHERE Ordinal=?)",
                    &[&balance, &car],
                )?;
            }
            Ok(())
        })
    }

    /// Puts everything that belongs to a car back to the reference. Returns the number of tables that changed.
    pub fn restore(&mut self, car: i64) -> Result<usize> {
        if !self.has_reference {
            return err("Choose an untouched database of the same game version as reference first");
        }
        if self.one::<i64>("SELECT COUNT(*) FROM stockref.Data_Car WHERE Id=?", &[&car])?.unwrap_or(0) == 0 {
            return err("The reference does not have this car");
        }
        self.bring_back(car, "stockref", None)
    }

    /// Copies the rows of a car from another attached database, for all of its tables or for some
    pub(crate) fn bring_back(&mut self, car: i64, schema: &str, only: Option<&[&str]>) -> Result<usize> {
        let body_list = "SELECT CarBodyID FROM {}.List_UpgradeCarBody WHERE Ordinal=";
        let tables = self.list::<String>("SELECT name FROM main.sqlite_master WHERE type='table'", &[])?;
        let mut bodies: Vec<i64> = self.list(&format!("{}?", body_list.replace("{}", "main")), &[&car])?;
        bodies.extend(self.list::<i64>(&format!("{}?", body_list.replace("{}", schema)), &[&car])?);
        bodies.sort_unstable();
        bodies.dedup();
        let bodies = bodies.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        self.atomic(|db| {
            let mut changed = 0;
            for table in tables.into_iter().filter(|t| only.is_none_or(|o| o.contains(&t.as_str()))) {
                let columns = db.columns(&table)?;
                let find = |name: &str| columns.iter().find(|c| c.name.eq_ignore_ascii_case(name)).map(|c| q(&c.name));
                let mine = if table == "Data_Car" || table == "CarTrackOffsets" {
                    format!("Id={car}")
                } else if table == "Data_CarBody" || table == "Data_CarBody_DummyAxle" {
                    format!("Id IN ({bodies})")
                } else if table == "List_UpgradeTireCompoundFictionModOverride" {
                    format!("PartId>={0} AND PartId<{0}+1000", car * 1000)
                } else if !(table.starts_with("List_") || table == "CarPartPositions" || table == "UpgradePresetPackages") {
                    continue;
                } else if let Some(c) = find("Ordinal") {
                    format!("{c}={car}")
                } else if let Some(c) = find("CarBodyID") {
                    format!("{c} IN ({bodies})")
                } else {
                    continue;
                };
                let known = db.columns_in(schema, &table)?;
                if known.len() != columns.len() || !columns.iter().all(|c| known.iter().any(|k| k.name.eq_ignore_ascii_case(&c.name))) {
                    continue;
                }
                let list = columns.iter().map(|c| q(&c.name)).collect::<Vec<_>>().join(",");
                let (name, side) = (q(&table), |schema: &str| format!("SELECT {list} FROM {schema}.{} WHERE {mine}", q(&table)));
                let (now, then) = (side("main"), side(schema));
                let sql = format!("SELECT (SELECT COUNT(*) FROM ({now} EXCEPT {then})) + (SELECT COUNT(*) FROM ({then} EXCEPT {now}))");
                if db.one::<i64>(&sql, &[])?.unwrap_or(0) == 0 {
                    continue;
                }
                db.exec(&format!("DELETE FROM main.{name} WHERE {mine}"), &[])?;
                db.exec(&format!("INSERT INTO main.{name} ({list}) {then}"), &[])?;
                changed += 1;
            }
            Ok(changed)
        })
    }
}
