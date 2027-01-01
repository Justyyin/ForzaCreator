//! More changes to cars: categories, release dates, engine names, body parts, wheelbase, gearboxes, and going back.
//! They follow the Forza Mod Tool by JXRDN and Draff.

use crate::{Database, Result, cars::CHOICES, err, handling::{self, get, number, set, whole}, names, q};
use rusqlite::types::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The category of a car in the game's car list
#[derive(Debug, Clone, PartialEq)]
pub struct Bucket {
    pub id: i64,
    pub name: String,
    /// Holds other categories; cars cannot belong to it directly
    pub group: bool,
}

/// Parts of the body that can be bought: table, the column of ready-made tunes, name
pub const BODY_PARTS: [(&str, &str, &str); 5] = [
    ("List_UpgradeCarBodyFrontBumper", "FrontBumper", "Front bumpers"),
    ("List_UpgradeCarBodyRearBumper", "RearBumper", "Rear bumpers"),
    ("List_UpgradeCarBodySideSkirt", "SideSkirts", "Side skirts"),
    ("List_UpgradeCarBodyHood", "Hood", "Hoods"),
    (WINGS, "RearWing", "Rear wings"),
];
const WINGS: &str = "List_UpgradeRearWing";

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Geometry {
    /// Metres
    pub wheelbase: f64,
    /// Where the middle of the wheelbase lies along the car
    pub position: f64,
    /// Outer track of the model. Only kits that were added can change it.
    pub track: Option<[f64; 2]>,
}

/// What a car was built with and what it has now
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drive {
    Combustion,
    Electric,
    MadeElectric,
    MadeCombustion,
}

/// English names of the categories in FH6; the database only holds numbers of texts.
const BUCKETS: &[(u32, &str)] = &[
    (1895239187, "Cult Cars"), (1895239571, "GT Cars"), (1895239443, "Hot Hatch"), (1895238803, "Iconic Rally"),
    (1895238675, "Muscle"), (1895239059, "Offroad"), (1895238931, "Saloon Cars"), (1895238291, "Sports Cars"),
    (1895238163, "Supercars"), (2072449464, "World Classics"), (2072449336, "Modern Supercars"), (2072449208, "Retro Supercars"),
    (2072449080, "Hypercars"), (2072449976, "Retro Super Saloons"), (2072449720, "Utility Heroes"), (2072449592, "Retro Sports Cars"),
    (2072450488, "Modern Sports Cars"), (2072450360, "Modern Super Saloons"), (2072498616, "Classic Racers"), (2072498488, "Cult Cars"),
    (2072498360, "Rare Classics"), (2072498232, "Hot Hatch"), (2072499128, "Retro Hot Hatch"), (2072499000, "Super Hot Hatch"),
    (2072498872, "Extreme Track Toys"), (2072499640, "Classic Muscle"), (2072499512, "Rods and Customs"), (2072482232, "Retro Muscle"),
    (2072482104, "Modern Muscle"), (2072481976, "Retro Rally"), (2072481848, "Classic Rally"), (2072482744, "Rally Monsters"),
    (2072482616, "Modern Rally"), (2072482488, "GT Cars"), (2072482360, "Super GT"), (2072483256, "Unlimited Offroad"),
    (2072483128, "Sports Utility Heroes"), (2072400312, "Offroad"), (2072400184, "Unlimited Buggies"), (2072400056, "Classic Sports Cars"),
    (2072399928, "Track Toys"), (2072400824, "Vintage Racers"), (2072400696, "Trucks"), (2072400568, "Buggies"),
    (2072400440, "Drift Cars"), (2072401336, "Pickups & 4x4's"), (2072401208, "UTV's"), (2072383928, "Eclectic Domestics"),
    (2072383800, "Retro Racers"),
];

/// Number the game gives a text
fn text_hash(text: &str) -> u32 {
    text.encode_utf16().fold(u32::MAX, |h, c| (h ^ u32::from(c)).rotate_left(7))
}
/// How a database names a text of the table Upgrades
fn text_reference(key: &str) -> String {
    format!("_&{}", u64::from(text_hash("Upgrades")) << 32 | u64::from(text_hash(key)))
}

impl Database {
    /// Attaches the opened file as it was before any change.
    fn baseline(&mut self) -> Result<()> {
        if self.has_baseline {
            return Ok(());
        }
        if !self.source.is_file() {
            return err("The opened file is no longer there, so the original values cannot be read");
        }
        self.connection.execute("ATTACH ? AS loaded", [self.source.to_string_lossy()])?;
        self.has_baseline = true;
        Ok(())
    }

    /// The untouched database if it has this car, or else the file as it was opened
    pub(crate) fn origin(&mut self, car: i64) -> Result<&'static str> {
        if self.has_reference && self.one::<i64>("SELECT 1 FROM stockref.Data_Car WHERE Id=?", &[&car])?.is_some() {
            return Ok("stockref");
        }
        self.baseline()?;
        match self.one::<i64>("SELECT 1 FROM loaded.Data_Car WHERE Id=?", &[&car])? {
            Some(_) => Ok("loaded"),
            None => err("This car was added later, so there is nothing to go back to"),
        }
    }

    pub(crate) fn same_columns(&self, schema: &str, table: &str) -> Result<Option<String>> {
        let (ours, theirs) = (self.columns(table)?, self.columns_in(schema, table)?);
        let same = ours.len() == theirs.len() && ours.iter().all(|c| theirs.iter().any(|t| t.name.eq_ignore_ascii_case(&c.name)));
        Ok((same && !ours.is_empty()).then(|| ours.iter().map(|c| q(&c.name)).collect::<Vec<_>>().join(",")))
    }

    // ------------------------------------------------------------ list

    pub fn drive(&self, car: i64, media: &str, electric: bool) -> Result<Drive> {
        let known = self.has_reference && self.one::<i64>("SELECT 1 FROM stockref.Data_Car WHERE Id=?", &[&car])?.is_some();
        let was = if known {
            self.one::<i64>("SELECT 1 FROM stockref.List_UpgradeMotor WHERE Ordinal=? AND IsStock=1 LIMIT 1", &[&car]).unwrap_or(None).is_some()
        } else {
            self.has("Data_Motor", "MediaName") && self.one::<i64>("SELECT 1 FROM main.Data_Motor WHERE MediaName=? LIMIT 1", &[&media])?.is_some()
        };
        Ok(match (was, electric) {
            (false, false) => Drive::Combustion,
            (true, true) => Drive::Electric,
            (false, true) => Drive::MadeElectric,
            (true, false) => Drive::MadeCombustion,
        })
    }

    /// Cars whose ready-made tune comes with a widebody kit
    pub fn cars_with_kit(&self) -> Result<BTreeSet<i64>> {
        if !self.has("UpgradePresetPackages", "CarBody") {
            return Ok(BTreeSet::new());
        }
        let sql = "SELECT DISTINCT p.Ordinal FROM main.UpgradePresetPackages p JOIN main.List_UpgradeCarBody b ON b.Id=p.CarBody WHERE b.IsStock=0";
        Ok(self.list(sql, &[])?.into_iter().collect())
    }

    /// Cars that differ from the reference, or from the opened file without one
    pub fn changed_cars(&mut self) -> Result<BTreeSet<i64>> {
        let schema = if self.has_reference { "stockref" } else { "loaded" };
        self.baseline()?;
        let mut cars = BTreeSet::new();
        let bodies = "SELECT Ordinal FROM main.List_UpgradeCarBody WHERE CarBodyID=";
        for table in self.list::<String>("SELECT name FROM main.sqlite_master WHERE type='table'", &[])? {
            let owned = table.starts_with("List_") || ["Data_Car", "Data_CarBody", "CarTrackOffsets"].contains(&table.as_str());
            let columns = self.columns(&table)?;
            let find = |name: &str| columns.iter().find(|c| c.name.eq_ignore_ascii_case(name)).map(|c| q(&c.name));
            let owner = match table.as_str() {
                "Data_Car" | "CarTrackOffsets" => "x.Id".to_owned(),
                "Data_CarBody" => format!("({bodies}x.Id LIMIT 1)"),
                _ => match (find("Ordinal"), find("CarBodyID")) {
                    (Some(c), _) => format!("x.{c}"),
                    (_, Some(c)) => format!("({bodies}x.{c} LIMIT 1)"),
                    _ => continue,
                },
            };
            let Some(list) = self.same_columns(schema, &table)?.filter(|_| owned) else { continue };
            let table = q(&table);
            for (a, b) in [("main", schema), (schema, "main")] {
                let sql = format!("SELECT DISTINCT {owner} FROM (SELECT {list} FROM {a}.{table} EXCEPT SELECT {list} FROM {b}.{table}) x");
                cars.extend(self.list::<Option<i64>>(&sql, &[])?.into_iter().flatten());
            }
        }
        Ok(cars)
    }

    // ------------------------------------------------------------ categories

    pub fn buckets(&self) -> Result<Vec<Bucket>> {
        if !self.has("CarBuckets", "Name") || !self.has("Data_Car_Buckets", "CarBucket") {
            return Ok(Vec::new());
        }
        let parent = if self.has("CarBuckets", "ParentBucketId") { "Id IN (SELECT ParentBucketId FROM main.CarBuckets)" } else { "0" };
        let mut statement = self.connection.prepare(&format!("SELECT Id, COALESCE(Name,''), {parent} FROM main.CarBuckets"))?;
        let read = |r: &rusqlite::Row| Ok(Bucket { id: r.get(0)?, name: r.get(1)?, group: r.get(2)? });
        let mut list: Vec<Bucket> = statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?;
        for bucket in &mut list {
            if let Some(number) = bucket.name.strip_prefix("_&").and_then(|n| n.parse::<u64>().ok()) {
                let known = BUCKETS.iter().find(|b| b.0 == number as u32);
                bucket.name = known.map_or_else(|| format!("Category {}", bucket.id), |b| b.1.into());
            }
        }
        list.sort_by_key(|b| (b.name.to_lowercase(), b.id));
        Ok(list)
    }

    pub fn bucket(&self, car: i64) -> Result<Option<i64>> {
        if self.has("Data_Car_Buckets", "CarBucket") { self.one("SELECT CarBucket FROM main.Data_Car_Buckets WHERE CarId=?", &[&car]) } else { Ok(None) }
    }

    pub fn set_bucket(&mut self, cars: &[i64], bucket: i64) -> Result<()> {
        self.atomic(|db| {
            for car in cars {
                if db.exec("UPDATE main.Data_Car_Buckets SET CarBucket=? WHERE CarId=?", &[&bucket, car])? != 1 {
                    return err(format!("Car {car} has no category in this database; nothing was changed"));
                }
            }
            Ok(())
        })
    }

    // ------------------------------------------------------------ release dates

    /// The day a car appears in the game. An empty text means that it is there already.
    pub fn release_date(&self, car: i64) -> Result<Option<String>> {
        if !self.has("ContentOffersMapping", "ReleaseDateUTC") {
            return Ok(None);
        }
        let sql = "SELECT COALESCE(CAST(ReleaseDateUTC AS TEXT),'') FROM main.ContentOffersMapping WHERE ContentType=1 AND CAST(ContentId AS TEXT)=CAST(? AS TEXT) ORDER BY 1 DESC LIMIT 1";
        self.one(sql, &[&car])
    }

    /// Clears the dates or puts those of the opened file back. Returns the number of entries.
    pub fn set_released(&mut self, cars: &[i64], clear: bool) -> Result<usize> {
        if !self.has("ContentOffersMapping", "ReleaseDateUTC") {
            return err("This database has no release dates");
        }
        self.baseline()?;
        let mine = "ContentType=1 AND CAST(ContentId AS TEXT)=CAST(? AS TEXT)";
        let value = if clear { "''" } else { "(SELECT o.ReleaseDateUTC FROM loaded.ContentOffersMapping o WHERE o.Id=ContentOffersMapping.Id)" };
        let sql = format!("UPDATE main.ContentOffersMapping SET ReleaseDateUTC={value} WHERE {mine} AND COALESCE(ReleaseDateUTC,'') IS NOT COALESCE({value},'')");
        self.atomic(|db| cars.iter().map(|car| db.exec(&sql, &[car])).sum())
    }

    // ------------------------------------------------------------ prices and the Autoshow

    /// Forza Edition and Horizon Edition cars. Returns how many there are.
    pub fn set_editions_available(&mut self, available: bool) -> Result<usize> {
        let editions = "MediaName GLOB '*FE_[0-9][0-9]' OR MediaName GLOB '*FE_[0-9][0-9][0-9][0-9]' OR MediaName GLOB '*HE_[0-9][0-9]'";
        self.atomic(|db| match db.exec(&format!("UPDATE main.Data_Car SET NotAvailableInAutoshow=? WHERE {editions}"), &[&!available])? {
            0 => err("This database has no Forza Edition cars"),
            count => Ok(count),
        })
    }

    pub fn revert_prices(&mut self) -> Result<usize> {
        self.baseline()?;
        let old = "(SELECT o.BaseCost FROM loaded.Data_Car o WHERE o.Id=Data_Car.Id)";
        self.atomic(|db| db.exec(&format!("UPDATE main.Data_Car SET BaseCost={old} WHERE Id IN (SELECT Id FROM loaded.Data_Car) AND BaseCost IS NOT {old}"), &[]))
    }

    /// Puts grip, springs, bars and tires of a car back to the opened file.
    pub fn revert_handling(&mut self, car: i64) -> Result<usize> {
        self.baseline()?;
        if self.one::<i64>("SELECT 1 FROM loaded.Data_Car WHERE Id=?", &[&car])?.is_none() {
            return err("This car was added later, so there is nothing to go back to");
        }
        self.atomic(|db| {
            let mut changed = 0;
            for name in handling::HANDLING.iter().chain(&handling::SCALARS).filter(|c| db.has("Data_Car", c)) {
                let old = format!("(SELECT {name} FROM loaded.Data_Car WHERE Id=?1)");
                changed += db.exec(&format!("UPDATE main.Data_Car SET {name}={old} WHERE Id=?1 AND {name} IS NOT {old}"), &[&car])?.min(1);
            }
            Ok(changed + db.bring_back(car, "loaded", Some(&handling::HANDLING_TABLES))?)
        })
    }

    // ------------------------------------------------------------ names of engines

    /// Puts the car an engine comes from in front of its name, or takes it away again. Nothing else changes.
    pub fn name_stock_engines(&mut self, original: bool) -> Result<usize> {
        let origin = if self.has_reference {
            "stockref"
        } else {
            self.baseline()?;
            "loaded"
        };
        let sql = "SELECT e.EngineID id, r.EngineName name, MIN(c.Id) car, c.MediaName media, c.Year year, COUNT(*) users
                   FROM stockref.Data_Engine r JOIN stockref.List_UpgradeEngine u ON u.EngineID=r.EngineID AND u.IsStock=1
                   JOIN stockref.Data_Car c ON c.Id=u.Ordinal JOIN main.Data_Engine e ON e.EngineID=r.EngineID AND e.MediaName=r.MediaName
                   GROUP BY e.EngineID".replace("stockref", origin);
        let rows = self.rows(&sql, &[])?;
        self.atomic(|db| {
            let mut changed = 0;
            // An engine that several cars came with has no single origin.
            for row in rows.iter().filter(|r| whole(r, "users") == 1) {
                let text = |name: &str| if let Some(Value::Text(t)) = get(row, name) { t.trim() } else { "" };
                let year = names::year(whole(row, "car"), text("media"), whole(row, "year"));
                let maker = format!("{year} {}", names::friendly(text("media")));
                // The opened file can have such names already.
                let bare = text("name").strip_prefix(maker.as_str()).map_or(text("name"), |t| t.trim_start_matches([' ', '-']));
                let label = [maker.as_str(), bare].iter().filter(|t| !t.is_empty()).map(|t| t.to_string()).collect::<Vec<_>>();
                let name = if original { get(row, "name").cloned().unwrap_or(Value::Null) } else { Value::Text(label.join(" - ")) };
                changed += db.exec("UPDATE main.Data_Engine SET EngineName=?1 WHERE EngineID=?2 AND EngineName IS NOT ?1", &[&name, &whole(row, "id")])?;
            }
            Ok(changed)
        })
    }

    // ------------------------------------------------------------ body

    fn part_owner(table: &str, car: i64, body: i64) -> (&'static str, i64) {
        if table == WINGS { ("Ordinal", car) } else { ("CarBodyID", body) }
    }

    /// How many parts of each kind can be bought besides the one from the factory, in the order of `BODY_PARTS`
    pub fn body_parts(&self, car: i64, body: i64) -> Result<[Option<i64>; 5]> {
        let mut counts = [None; 5];
        for (count, (table, ..)) in counts.iter_mut().zip(BODY_PARTS) {
            let (column, owner) = Self::part_owner(table, car, body);
            if self.has(table, column) {
                *count = Some(self.count(table, &format!("{column}=? AND IsStock=0"), &[&owner])?);
            }
        }
        Ok(counts)
    }

    /// Adds a place for another part. The model for it has to be in the car's files.
    pub fn add_body_part(&mut self, car: i64, body: i64, kind: usize) -> Result<i64> {
        let table = BODY_PARTS[kind].0;
        let (column, owner) = Self::part_owner(table, car, body);
        let mut stock = self.rows(&format!("SELECT * FROM main.{table} WHERE {column}=? AND IsStock=1"), &[&owner])?;
        let Some(mut part) = stock.pop().filter(|_| stock.is_empty()) else { return err("There is no single part of the factory to copy") };
        let first = handling::block(body);
        let next: i64 = self.one(&format!("SELECT MAX(Sequence)+1 FROM main.{table} WHERE {column}=?"), &[&owner])?.unwrap_or(1);
        self.atomic(|db| {
            let id = db.free(table, "Id", first + 1..first + 100)?;
            for (name, value) in [("Id", id), ("IsStock", 0), ("Level", 1), ("Sequence", next), ("ManufacturerId", 492), ("Price", 1000), ("RequiresGraphics", 1)] {
                set(&mut part, name, value);
            }
            db.insert_row(table, &part)?;
            Ok(id)
        })
    }

    /// Removes the part that was added last. Those of the game stay.
    pub fn remove_body_part(&mut self, car: i64, body: i64, kind: usize) -> Result<i64> {
        let (table, preset, _) = BODY_PARTS[kind];
        let schema = self.origin(car)?;
        let (column, owner) = Self::part_owner(table, car, body);
        let first = handling::block(body);
        let sql = format!(
            "SELECT p.Id FROM main.{table} p WHERE p.{column}=?1 AND p.IsStock=0 AND p.Id>=?2 AND p.Id<?2+100
             AND NOT EXISTS (SELECT 1 FROM {schema}.{table} s WHERE s.Id=p.Id) ORDER BY p.Sequence DESC, p.Id DESC LIMIT 1"
        );
        let Some(id) = self.one::<i64>(&sql, &[&owner, &first])? else { return err("No part was added here; those of the game stay") };
        if self.has("UpgradePresetPackages", preset) && self.count("UpgradePresetPackages", &format!("{preset}=?"), &[&id])? > 0 {
            return err("A ready-made tune uses this part");
        }
        self.atomic(|db| db.exec(&format!("DELETE FROM main.{table} WHERE Id=?"), &[&id]).map(|_| id))
    }

    /// The kit was added by a mod, belongs to one car only and is not in the reference or the opened file.
    fn is_added_kit(&self, car: i64, body: i64) -> Result<bool> {
        let origin = if self.has_reference { "stockref" } else { "loaded" };
        Ok((self.has_reference || self.has_baseline)
            && self.count("List_UpgradeCarBody", "CarBodyID=?", &[&body])? == 1
            && self.count("List_UpgradeCarBody", "CarBodyID=? AND Ordinal=? AND IsStock=0", &[&body, &car])? == 1
            && self.one::<i64>(&format!("SELECT COUNT(*) FROM {origin}.Data_CarBody WHERE Id=?"), &[&body])? == Some(0)
            && self.one::<i64>(&format!("SELECT COUNT(*) FROM {origin}.List_UpgradeCarBody WHERE CarBodyID=?"), &[&body])? == Some(0))
    }

    pub fn geometry(&self, car: i64, body: i64) -> Result<Option<Geometry>> {
        if !self.has("Data_CarBody", "Wheelbase") || !self.has("Data_CarBody", "BottomCenterWheelbasePosZ") {
            return Ok(None);
        }
        let Some(row) = self.first("Data_CarBody", "Id=?", &[&body])? else { return Ok(None) };
        let (Some(wheelbase), Some(position)) = (number(&row, "Wheelbase"), number(&row, "BottomCenterWheelbasePosZ")) else { return Ok(None) };
        let track = match (number(&row, "ModelFrontTrackOuter"), number(&row, "ModelRearTrackOuter")) {
            (Some(front), Some(rear)) if self.is_added_kit(car, body)? => Some([front, rear]),
            _ => None,
        };
        Ok(Some(Geometry { wheelbase, position, track }))
    }

    pub fn set_geometry(&mut self, car: i64, body: i64, new: &Geometry) -> Result<()> {
        if !(new.wheelbase > 0.0 && new.wheelbase <= 50.0 && new.position.is_finite()) {
            return err("The wheelbase has to be between 0 and 50 metres");
        }
        if new.track.iter().flatten().any(|t| !(*t > 0.0 && *t <= 10.0)) {
            return err("The track has to be between 0 and 10 metres");
        }
        if new.track.is_some() && !self.is_added_kit(car, body)? {
            return err("The track of the model can only be changed for kits that were added");
        }
        self.atomic(|db| {
            db.exec("UPDATE main.Data_CarBody SET Wheelbase=?, BottomCenterWheelbasePosZ=? WHERE Id=?", &[&new.wheelbase, &new.position, &body])?;
            if let Some([front, rear]) = new.track {
                db.exec("UPDATE main.Data_CarBody SET ModelFrontTrackOuter=?, ModelRearTrackOuter=? WHERE Id=?", &[&front, &rear, &body])?;
            }
            Ok(())
        })
    }

    /// Direct offsets of the wheels in millimetres: front, rear, and both again for the wider upgrade. Forza Motorsport has them
    /// instead of a choice of track widths.
    pub fn track_offsets(&self, car: i64) -> Result<Option<[f64; 4]>> {
        if OFFSETS.iter().any(|c| !self.has("CarTrackOffsets", c)) || self.has("List_UpgradeCarBodyTrackSpacingFront", "Spacing") {
            return Ok(None);
        }
        let row = self.first("CarTrackOffsets", "Id=?", &[&car])?.unwrap_or_default();
        Ok(Some(OFFSETS.map(|c| (number(&row, c).unwrap_or(0.0) * 1e6).round() / 1e3)))
    }

    pub fn set_track_offsets(&mut self, car: i64, values: [f64; 4]) -> Result<()> {
        if values.iter().any(|v| !(-1000.0..=1000.0).contains(v)) {
            return err("The offsets lie between -1000 and 1000 mm");
        }
        let [a, b, c, d] = values.map(|v| (v * 1000.0).round() / 1e6);
        self.atomic(|db| {
            let [w, x, y, z] = OFFSETS;
            if db.exec(&format!("UPDATE main.CarTrackOffsets SET {w}=?,{x}=?,{y}=?,{z}=? WHERE Id=?"), &[&a, &b, &c, &d, &car])? == 0 {
                db.insert("CarTrackOffsets", &[("Id", &car), (w, &a), (x, &b), (y, &c), (z, &d)])?;
            }
            Ok(())
        })
    }

    /// Puts rims, tires and track widths of a body back. Returns the number of lists that changed.
    pub fn reset_fitment(&mut self, car: i64, body: i64) -> Result<usize> {
        let mut schema = self.origin(car)?;
        let there = |db: &Self, schema: &str| db.one::<i64>(&format!("SELECT 1 FROM {schema}.Data_CarBody WHERE Id=?"), &[&body]);
        let mut from = body;
        if self.has("Data_CarBody", "Id") && there(self, schema)?.is_none() {
            // A kit of a mod starts with copies of the factory's parts.
            let stock = car * 1000;
            if schema == "stockref" && (stock + 1..stock + 10).contains(&body) {
                from = stock;
            } else {
                self.baseline()?;
                schema = "loaded";
            }
        }
        let shift = handling::block(body) - handling::block(from);
        self.atomic(|db| {
            let mut changed = 0;
            let lists = CHOICES.iter().map(|c| if c.body { (c.table, "CarBodyId", from, body, shift) } else { (c.table, "Ordinal", car, car, 0) });
            for (table, owner, old, id, shift) in lists.chain([("CarTrackOffsets", "Id", car, car, 0)]) {
                let Some(list) = db.same_columns(schema, table)?.filter(|_| db.has(table, owner)) else { continue };
                let columns = db.columns(table)?;
                let take = columns.iter().map(|c| match c.name.as_str() {
                    n if n.eq_ignore_ascii_case(owner) => id.to_string(),
                    n if n.eq_ignore_ascii_case("Id") => format!("{}+{shift}", q(n)),
                    n => q(n),
                });
                let now = format!("SELECT {list} FROM main.{table} WHERE {owner}={id}");
                let then = format!("SELECT {} FROM {schema}.{table} WHERE {owner}={old}", take.collect::<Vec<_>>().join(","));
                if db.one::<i64>(&format!("SELECT (SELECT COUNT(*) FROM ({now} EXCEPT {then}))+(SELECT COUNT(*) FROM ({then} EXCEPT {now}))"), &[])? != Some(0) {
                    db.exec(&format!("DELETE FROM main.{table} WHERE {owner}={id}"), &[])?;
                    db.exec(&format!("INSERT INTO main.{table} ({list}) {then}"), &[])?;
                    changed += 1;
                }
            }
            Ok(changed)
        })
    }

    // ------------------------------------------------------------ gearboxes

    /// Six gears for an electric car. Returns the number of better gearboxes that can be bought.
    pub fn fit_manual(&mut self, car: i64) -> Result<i64> {
        const GEARS: &str = "List_UpgradeDrivetrainTransmission";
        if !self.has("List_UpgradeMotor", "MotorID") || self.count("List_UpgradeMotor", "Ordinal=? AND IsStock=1", &[&car])? == 0 {
            return err("Only electric cars need this; the others have gears already");
        }
        if !self.has(GEARS, "DrivetrainID") || self.count("List_UpgradeDrivetrain", "Ordinal=? AND IsStock=1", &[&car])? == 0 {
            return err("This car has no drivetrain that could be replaced");
        }
        let better = format!("(SELECT COUNT(*) FROM main.{GEARS} t WHERE t.DrivetrainID=u.DrivetrainID AND t.IsStock=0)");
        let same = if self.has("Data_Car", "DriveTypeID") { "(c.DriveTypeID IS (SELECT DriveTypeID FROM main.Data_Car WHERE Id=?1))" } else { "?1" };
        let sql = format!(
            "SELECT c.PowertrainID power, u.DrivetrainID train, u.PowertrainId link, u.ManufacturerId maker, {better} better FROM main.Data_Car c
             JOIN main.List_UpgradeDrivetrain u ON u.Ordinal=c.Id AND u.IsStock=1 WHERE c.NumGears=6 AND {better}>=4
             AND EXISTS (SELECT 1 FROM main.List_UpgradeEngine e WHERE e.Ordinal=c.Id AND e.IsStock=1) ORDER BY {same} DESC, better DESC, c.Id LIMIT 1"
        );
        let Some(donor) = self.row(&sql, &[&car])? else { return err("No car in this database has six gears with upgrades") };
        let of = |name| whole(&donor, name);
        self.atomic(|db| {
            db.exec("UPDATE main.Data_Car SET PowertrainID=?, NumGears=6 WHERE Id=?", &[&of("power"), &car])?;
            db.exec(
                "UPDATE main.List_UpgradeDrivetrain SET DrivetrainID=?, PowertrainId=?, ManufacturerId=? WHERE Ordinal=? AND IsStock=1",
                &[&of("train"), &of("link"), &of("maker"), &car],
            )?;
            Ok(of("better"))
        })
    }

    /// After an electric car got an engine: every drivetrain gets gears of a combustion car and keeps its driven wheels.
    /// Returns false if this database does not describe gearboxes.
    pub(crate) fn fit_gears(&self, car: i64, prefer: i64) -> Result<bool> {
        let gears = "List_UpgradeDrivetrainTransmission";
        if !["NumGears", "GearRatio1", "GearRatio2"].iter().all(|c| self.has(gears, c)) || !self.has("Data_Drivetrain", "ShiftSystemID") {
            return Ok(false);
        }
        let part = |name: &str| format!("AND EXISTS (SELECT 1 FROM main.List_UpgradeDrivetrain{name} p WHERE p.DrivetrainID=u.DrivetrainID AND p.IsStock=1)");
        let parts = ["Clutch", "Driveline", "Differential"].map(part).join(" ");
        let sql = format!(
            "SELECT u.DrivetrainID train, u.PowertrainId link, u.ManufacturerId maker, t.NumGears-1 gears FROM main.List_UpgradeDrivetrain u
             JOIN main.Data_Car c ON c.Id=u.Ordinal JOIN main.Data_Drivetrain d ON d.DrivetrainID=u.DrivetrainID
             JOIN main.{gears} t ON t.DrivetrainID=u.DrivetrainID AND t.IsStock=1
             WHERE u.IsStock=1 AND d.DrivetypeID=? AND d.ShiftSystemID<>5 AND c.EngineConfigID<>6 AND c.Displacement>0
             AND EXISTS (SELECT 1 FROM main.List_UpgradeEngine e WHERE e.Ordinal=c.Id AND e.IsStock=1)
             AND NOT EXISTS (SELECT 1 FROM main.List_UpgradeMotor m WHERE m.Ordinal=c.Id AND m.IsStock=1)
             AND t.NumGears>2 AND t.GearRatio1>0 AND t.GearRatio2>0 {parts}
             ORDER BY (c.Id=?) DESC, (t.NumGears=7) DESC, (d.ShiftSystemID=1) DESC,
             (SELECT COUNT(*) FROM main.{gears} p WHERE p.DrivetrainID=u.DrivetrainID AND p.IsStock=0) DESC, c.Id, u.Id LIMIT 1"
        );
        let own = "SELECT u.Id id, u.IsStock stock, d.DrivetypeID kind FROM main.List_UpgradeDrivetrain u
                   LEFT JOIN main.Data_Drivetrain d ON d.DrivetrainID=u.DrivetrainID WHERE u.Ordinal=?";
        for option in self.rows(own, &[&car])? {
            let kind = whole(&option, "kind");
            let Some(donor) = self.row(&sql, &[&kind, &prefer])? else { return err("No car in this database has fitting gears for this drivetrain") };
            let of = |name| whole(&donor, name);
            let text = "UPDATE main.List_UpgradeDrivetrain SET DrivetrainID=?, PowertrainId=?, ManufacturerId=? WHERE Id=?";
            self.exec(text, &[&of("train"), &of("link"), &of("maker"), &whole(&option, "id")])?;
            if whole(&option, "stock") == 1 {
                self.exec("UPDATE main.Data_Car SET PowertrainID=?, NumGears=? WHERE Id=?", &[&of("link"), &of("gears"), &car])?;
                if self.has("Data_Car", "DriveTypeID") {
                    self.exec("UPDATE main.Data_Car SET DriveTypeID=? WHERE Id=?", &[&kind, &car])?;
                }
            }
        }
        Ok(true)
    }

    // ------------------------------------------------------------ names of track widths

    /// Gives every track width of a car its own entry in the menu, named by its size. Returns the texts that Upgrades.str needs.
    pub fn name_track_widths(&mut self, cars: &[i64]) -> Result<BTreeMap<String, String>> {
        if ["Id", "TypeId", "IsException", "Name", "Level", "SortOrder", "Description"].iter().any(|c| !self.has("Upgrades", c)) {
            return err("This database does not name its upgrades in a known way");
        }
        self.atomic(|db| {
            let mut texts = BTreeMap::new();
            for car in cars {
                for body in db.bodies(*car)? {
                    for (table, axle, number) in [("List_UpgradeCarBodyTrackSpacingFront", "Front", 42), ("List_UpgradeCarBodyTrackSpacingRear", "Rear", 43)] {
                        db.name_widths(table, axle, number, body, &mut texts)?;
                    }
                }
            }
            Ok(texts)
        })
    }

    fn name_widths(&self, table: &str, axle: &str, part: i64, body: i64, texts: &mut BTreeMap<String, String>) -> Result<()> {
        if !self.has(table, "Spacing") {
            return Ok(());
        }
        let rows = self.rows(&format!("SELECT Id, Spacing, Level FROM main.{table} WHERE CarBodyId=? AND IsStock=0"), &[&body])?;
        if rows.is_empty() {
            return Ok(());
        }
        let named = self.has("UpgradeTypes", "PartName");
        let kind = if named { format!("PartName='TrackSpacing{axle}'") } else { format!("PartEnum={part}") };
        let Some(kind) = self.one::<i64>(&format!("SELECT Id FROM main.UpgradeTypes WHERE {kind} AND IsException=0"), &[])? else {
            return err("This database has no entry for track widths");
        };
        let template = self.first("Upgrades", "TypeId=? AND IsException=0 ORDER BY (Level BETWEEN 1 AND 3) DESC, Level DESC", &[&kind])?;
        let Some(template) = template else { return err("This database has no name for track widths to copy") };
        for row in rows {
            let metres = number(&row, "Spacing").unwrap_or(0.0);
            let size = (metres * 500.0 * 1e4).round() / 1e4;
            let stem = format!("FMT_TrackWidthPerSide_{axle}_{size}");
            let (name, about) = (format!("{stem}_Name"), format!("{stem}_Description"));
            let (name_link, about_link) = (text_reference(&name), text_reference(&about));
            texts.insert(name, format!("{size} mm"));
            texts.insert(about, format!("{axle} track width offset: {size} mm per side."));
            let level = match self.one::<i64>("SELECT Level FROM main.Upgrades WHERE TypeId=? AND IsException=0 AND Name=?", &[&kind, &name_link])? {
                Some(level) => level,
                None => {
                    let start = i64::from(text_hash(&stem) % 1_000_000_000);
                    let taken = format!("SELECT 1 FROM main.Upgrades WHERE TypeId=?1 AND Level=?2 UNION SELECT 1 FROM main.{table} WHERE Level=?2");
                    let mut level = 1000 + start;
                    while self.one::<i64>(&taken, &[&kind, &level])?.is_some() {
                        level += 1;
                    }
                    let mut id = 1_000_000_000 + start;
                    while self.count("Upgrades", "Id=?", &[&id])? > 0 {
                        id += 1;
                    }
                    let mut entry = template.clone();
                    set(&mut entry, "Id", id);
                    set(&mut entry, "Level", level);
                    set(&mut entry, "SortOrder", (metres * 1e6).round() as i64);
                    set(&mut entry, "Name", name_link);
                    set(&mut entry, "Description", about_link);
                    self.insert_row("Upgrades", &entry)?;
                    level
                }
            };
            self.exec(&format!("UPDATE main.{table} SET Level=? WHERE Id=?"), &[&level, &whole(&row, "Id")])?;
        }
        Ok(())
    }
}

const OFFSETS: [&str; 4] = ["FrontOffset", "RearOffset", "UpgradeFrontOffset", "UpgradeRearOffset"];
