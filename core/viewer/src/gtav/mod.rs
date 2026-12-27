//! Pages for GTA V, for files as FiveM uses them.

mod files_page;
mod fivem_page;
mod meta_page;
mod textures_page;

pub use files_page::FilesPage;
pub use fivem_page::FiveMPage;
pub use meta_page::MetaPage;
pub use textures_page::TexturesPage;

pub type YtdPage = TexturesPage<torqsmith_formats::gtav::rsc::Resource>;

use std::path::PathBuf;

fn work() -> PathBuf {
    crate::store::folder().join("GTA V")
}
