//! File formats of the ForzaTech engine, ported from ForzaTech Studio (C#).
//! No GUI, no GPU and no platform code lives here.

pub mod autocarbin;
pub mod assets;
pub mod builder;
pub mod animation;
pub mod base64;
pub mod bundle;
pub mod bxml;
pub mod car;
pub mod carbin;
pub mod clipd;
pub mod codec;
pub mod display;
pub mod donor;
pub mod colors;
pub mod convert;
pub mod export;
pub mod fbx;
pub mod games;
pub mod geometry;
pub mod fxb;
pub mod gltf;
pub mod gtaiv;
pub mod gtasa;
pub mod gtav;
pub mod import;
pub mod inspect;
pub mod library;
pub mod lamp_glass;
pub mod lamps;
pub mod lights;
pub mod lzx;
pub mod menu;
pub mod material;
pub mod merge;
pub mod mesh;
pub mod model;
mod name_table;
pub mod names;
pub mod neon;
pub mod obj;
pub mod params;
pub mod paint_area;
pub mod paints;
pub mod physics;
pub mod profile;
pub mod rage;
mod bc6;
pub mod graphics;
pub mod light_logic;
pub mod night;
pub mod particles;
pub mod plates;
pub mod reader;
mod revision;
pub mod bake;
pub mod simplify;
pub mod maps;
pub mod recipes;
pub mod rim;
pub mod scene;
pub mod skeld;
pub mod stardots;
pub mod soundbank;
pub mod strings;
pub mod texture;
pub mod texture_write;
pub mod minizip;
pub mod telemetry;
pub mod vorbis;
pub mod tires;
pub mod tune;
pub mod tuner;
pub mod transform;
pub mod uv;
pub mod validate;
pub mod weather;
pub mod xbox;
pub mod xml;
pub mod zip;
pub mod zip_write;

/// A readable error; the text is shown to the user as is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn err<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error(msg.into()))
}

pub use glam;
