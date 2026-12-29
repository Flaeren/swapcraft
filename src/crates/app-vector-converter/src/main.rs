//! Vector Converter: SVG, AI, EPS, DXF, EMF and WMF drawings to PDF, SVG, PNG or DXF, offline on the VectorCraft engine.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use vf_core::engine::VECTORCRAFT;
use vf_ui::{Config, FormatDef};

static CONFIG: Config = Config {
    title: "Vector Converter",
    engine: VECTORCRAFT,
    engine_name: "VectorCraft",
    exts: vf_core::routes::VECTOR_EXTS,
    out_ext: "pdf",
    formats: &[
        FormatDef { ext: "pdf", label: "PDF", args: &[] },
        FormatDef { ext: "svg", label: "SVG", args: &[] },
        FormatDef { ext: "png", label: "PNG", args: &[] },
        FormatDef { ext: "dxf", label: "DXF", args: &[] },
    ],
    same_type: None,
    quality: None,
    runner: None,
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
