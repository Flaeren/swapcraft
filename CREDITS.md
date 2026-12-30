# Credits and third-party notices

SwapCraft (formerly voidflare) is a thin, friendly layer on top of other people's work. This file says whose.

## Author

SwapCraft is made by Gabriele Denaro: [GitHub: Flaeren](https://github.com/Flaeren) · [gabrieledenaro.com](https://gabrieledenaro.com).

## The conversion engines: the ArtCraft suite

Every conversion is done by a command-line engine from the [ArtCraft](https://getartcraft.com) suite. We did not write them and we are grateful to the people who did.

| SwapCraft app | Engine |
|---|---|
| Word to PDF | WordCraft |
| Excel to PDF | GridCraft |
| Slides to PDF | DeckCraft |
| PDF Tools | PdfCraft; the OCR is OCRoid, our own engine |
| OCRoid | OCRoid, our own engine (see below); PdfCraft draws the pages of a PDF |
| DWG to PDF | CADCraft (a build with one local fix and a font, see below) |
| Image Converter | PhotoCraft |
| Vector Converter | VectorCraft |
| Audio Converter | SoundCraft |
| Video Converter | FilmCraft |
| E-book Converter | WordCraft (PDF and Word) and VectorCraft (EPUB pages that are SVG drawings); reading EPUB and Kindle books and writing EPUB is SwapCraft's own Rust code |
| Mail Converter | WordCraft (PDF) and MailCraft (Outlook PST files); reading messages and mailboxes is SwapCraft's own Rust code |

- Versions in SwapCraft 0.11.5: WordCraft 0.22.0, GridCraft 0.20.0, DeckCraft 0.20.0, PdfCraft 0.23.2, CADCraft 0.21.0, PhotoCraft 0.24.6, SoundCraft 0.21.0, FilmCraft 0.21.1, VectorCraft 0.27.0, MailCraft 0.19.0, OCRoid 0.1.0. They are pinned, with their SHA-256, in [`src/engines.json`](src/engines.json).
- The engines are distributed under the terms **MIT License or Apache License 2.0, at your option**, as stated in the `NOTICE` file shipped with each engine.
- When an app brings its own engine (always for DWG to PDF, and for the others unless your PC already has a tested ArtCraft one, in which case nothing of it is copied and its own licence files stay in its installation), the pack carries it unmodified (apart from CADCraft) in the app's own folder, together with its `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE` and `ATTRIBUTION` files. Those files list the further components, fonts and models each engine bundles, with their own licences. **Keep them next to the engine if you redistribute it.**
- The ArtCraft name, logo and trademarks are **not** covered by those licences and are not used by SwapCraft as its own. SwapCraft is an independent project and is not affiliated with or endorsed by the ArtCraft team. Where we mention ArtCraft we do it in plain text and link to their site.

### CADCraft and the local fix

The DWG to PDF app uses a CADCraft build that contains a small fix for blocks inserted with a tilted extrusion direction (they were drawn in the wrong place). The change is published as `src/vendor/cadcraft-tilted-insert.patch`. The same approach (map the insertion point to the world coordinates and keep the block flat) is proposed in the upstream issue [storytold/cadcraft#1158](https://github.com/storytold/cadcraft/issues/1158), which was reported by someone else; we checked our build against the test file from that issue. We intend to drop the patch as soon as the upstream project fixes the problem. The patched build is not stored in this repository.

The same build carries the font **PT Sans Narrow** (copyright 2010 ParaType Ltd., SIL Open Font License 1.1), which stands in when a drawing uses a narrow font the PC does not have. The font and its licence are in `src/vendor/cadcraft-fonts`, from the [Google Fonts repository](https://github.com/google/fonts/tree/main/ofl/ptsansnarrow), unchanged.

### OCRoid

[OCRoid](https://github.com/Flaeren/ocroid) reads the text of scans and photos. Its code is ours, under the GNU GPL 3.0 or later. Its models come from [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) by the PaddlePaddle Authors (Apache-2.0); we trained the one that reads the lines further on Italian text, part of it from documents published on dati.gov.it under CC BY 4.0. It runs on [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT, Microsoft Corporation) through the [ort](https://github.com/pykeio/ort) crate.

## Libraries we build on

SwapCraft is written in Rust. The interface uses [egui](https://github.com/emilk/egui) and `eframe` (MIT OR Apache-2.0), through the forks the ArtCraft launchers use, and the other crates listed in `src/Cargo.lock` under their own licences (MIT, Apache-2.0 or similar). PDF merging uses [lopdf](https://github.com/J-F-Liu/lopdf). E-mail messages and mailboxes are read with [mail-parser](https://github.com/stalwartlabs/mail-parser) (Apache-2.0 OR MIT).

OGG files and the sound of WebM videos are encoded with **libvorbis** and the **aoTuV** tuning (Xiph.org Foundation and Aoyumi, BSD-3-Clause), compiled in through [vorbis_rs](https://github.com/ComunidadAylas/vorbis-rs) by Alejandro González (BSD-3-Clause); the picture of WebM videos with [rav1e](https://github.com/xiph/rav1e) (BSD-2-Clause, with the AOMedia patent licence in its `PATENTS` file). WAV files are read with [hound](https://github.com/ruuda/hound) (Apache-2.0). JSON, YAML, TOML and CSV data are read and written with [serde_json](https://github.com/serde-rs/json), [serde-saphyr](https://github.com/bourumir-wyngs/serde-saphyr), [toml](https://github.com/toml-rs/toml) (MIT OR Apache-2.0) and [csv](https://github.com/BurntSushi/rust-csv) (Unlicense OR MIT). The notices the BSD licences ask for travel with the programs in `THIRD-PARTY-NOTICES.txt` (source: `src/licenses/third-party/`).

## Apple iWork files

Reading Apple Numbers files is SwapCraft's own Rust code (`src/crates/vf-core/src/iwork.rs`), written from the open reverse-engineering work of others, all under the MIT licence: [numbers-parser](https://github.com/masaccio/numbers-parser) by Jon Connell (the cell storage format and the message layout), [iWorkFileFormat](https://github.com/obriensp/iWorkFileFormat) by Peter O'Brien (the IWA container and the first description of the format) and [keynote-parser](https://github.com/psobot/keynote-parser) by Peter Sobot (the IWA codec). No code of theirs is copied; the format knowledge is. Apple, Numbers, Pages and Keynote are trademarks of Apple Inc.; SwapCraft is not affiliated with Apple.

## Fonts and artwork

Fonts are credited in each engine's `ATTRIBUTION.md` and in the licences of the Rust crates that carry them. The wordmark "voidflare" in the logo and on the website is set in **Michroma**, copyright 2011 The Michroma Project Authors ([source](https://github.com/googlefonts/Michroma-font)), under the [SIL Open Font License 1.1](https://scripts.sil.org/OFL); the logo uses it as outlines (`src/tools/make_logo.py`). The text of the website is set in **Instrument Sans** (copyright 2022 The Instrument Sans Project Authors, [source](https://github.com/Instrument/instrument-sans)) and **JetBrains Mono** (copyright 2020 The JetBrains Mono Project Authors, [source](https://github.com/JetBrains/JetBrainsMono)), both under the SIL Open Font License 1.1. The website serves its own copy of the three fonts (latin subset, with their OFL texts) and requests nothing from Google. The SwapCraft programs carry their own copy of **Inter** (copyright 2016 The Inter Project Authors, [source](https://github.com/rsms/inter)) and **IBM Plex Mono** (copyright 2017 IBM Corp., Reserved Font Name "Plex", [source](https://github.com/IBM/plex)), both under the SIL Open Font License 1.1, taken from their authors' official releases; the licence texts are next to the fonts in `src/crates/vf-ui/assets/fonts`. The flame mark, the SwapCraft butterfly icon and the app icons were made for this project.

## Translations

English is the source language. The Italian, Spanish, French and German texts were written with machine help and **have not yet been reviewed by native speakers**. Corrections are very welcome.

## Licence of SwapCraft itself

SwapCraft's own code is licensed under the [GNU GPL 3.0 or later](LICENSE). Versions published before this change remain available under MIT or Apache-2.0.
