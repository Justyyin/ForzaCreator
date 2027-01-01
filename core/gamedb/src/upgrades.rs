//! Numbers of the upgrades of a car, as its carbin names them.

use crate::{Database, Result, handling::{get, number, whole}, q};
use rusqlite::types::Value;

/// One entry of the upgrade menu
#[derive(Debug, Clone, PartialEq)]
pub struct UpgradeId {
    pub id: i64,
    pub level: i64,
    pub stock: bool,
    /// Body the part belongs to, or the body itself; 0 for parts of the whole car
    pub body: i64,
    pub price: Option<i64>,
}

/// Part types whose table has another name
const ALIASES: [(&str, &str); 7] = [
    ("SideSkirts", "CarBodySideSkirt"), ("WeightReduction", "CarBodyWeight"), ("SingleTurbo", "EngineTurboSingle"), ("TwinTurbo", "EngineTurboTwin"),
    ("QuadTurbo", "EngineTurboQuad"), ("SuperchargerCSC", "EngineCSC"), ("SuperchargerDSC", "EngineDSC"),
];

impl Database {
    /// Upgrades of a type of the carbin that this car has. Empty when the database does not know the car or the type.
    pub fn upgrade_ids(&self, car: i64, kind: &str) -> Result<Vec<UpgradeId>> {
        let name = ALIASES.iter().find(|a| a.0 == kind).map_or(kind, |a| a.1);
        let Some((table, columns)) = ["", "CarBody", "Engine"].iter().find_map(|p| {
            let table = format!("List_Upgrade{p}{name}");
            self.columns(&table).ok().filter(|c| !c.is_empty()).map(|c| (table, c))
        }) else {
            return Ok(Vec::new());
        };
        let find = |n: &str| columns.iter().find(|c| c.name.eq_ignore_ascii_case(n)).map(|c| q(&c.name));
        let body = find("CarBodyID");
        let owner = if let Some(c) = find("Ordinal") {
            format!("{c}=?1")
        } else if let Some(c) = &body {
            format!("{c} IN (SELECT CarBodyID FROM main.List_UpgradeCarBody WHERE Ordinal=?1)")
        } else if let Some(c) = find("EngineID") {
            format!("{c} IN (SELECT EngineID FROM main.List_UpgradeEngine WHERE Ordinal=?1)")
        } else {
            return Ok(Vec::new());
        };
        let (Some(id), Some(level), Some(stock)) = (find("Id"), find("Level"), find("IsStock")) else { return Ok(Vec::new()) };
        let (body, price) = (body.unwrap_or("0".into()), find("Price").unwrap_or("NULL".into()));
        let sql = format!("SELECT {id} id, {level} level, {stock} stock, {body} body, {price} price FROM main.{} WHERE {owner} ORDER BY body, stock DESC, level, id", q(&table));
        let rows = self.rows(&sql, &[&car])?;
        Ok(rows.iter().map(|r| UpgradeId { id: whole(r, "id"), level: whole(r, "level"), stock: whole(r, "stock") != 0, body: whole(r, "body"), price: get(r, "price").filter(|v| **v != Value::Null).and_then(|_| number(r, "price")).map(|p| p as i64) }).collect())
    }
}
