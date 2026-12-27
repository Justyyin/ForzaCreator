//! Pages for GTA IV on the PC.

mod archive_page;
mod data_page;

pub use archive_page::ArchivePage;
pub use data_page::DataPage;

pub type WtdPage = crate::gtav::TexturesPage<torqsmith_formats::gtaiv::rsc::Resource>;

fn work() -> std::path::PathBuf {
    crate::store::folder().join("GTA IV")
}
