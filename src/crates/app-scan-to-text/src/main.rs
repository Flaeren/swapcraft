//! OCRoid: the words of scans and photos, to a text file or invisibly over the pages of a searchable PDF. OCRoid, our own
//! engine, reads them; PdfCraft (inside the app) draws the pages of a PDF.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use vf_core::engine::OCROID;
use vf_ui::{Config, FormatDef};

static CONFIG: Config = Config {
    title: "OCRoid",
    engine: OCROID,
    engine_name: "OCRoid",
    exts: vf_core::ocr::SOURCE_EXTS,
    out_ext: "txt",
    formats: &[FormatDef { ext: "txt", label: "Text (TXT)", args: &[] }, FormatDef { ext: "pdf", label: "Searchable PDF", args: &[] }],
    same_type: Some(1),
    quality: None,
    runner: Some(vf_core::ocr::convert),
    options: &[],
    password_env: None,
    ask_password: None,
    icon_256: include_bytes!("../assets/icon_256.rgba"),
    icon_128: include_bytes!("../assets/icon_128.rgba"),
    catalog: include_str!("../assets/strings.tsv"),
};

fn main() -> eframe::Result {
    vf_ui::run(&CONFIG)
}
