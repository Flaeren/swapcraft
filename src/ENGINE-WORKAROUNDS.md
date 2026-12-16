# Where SwapCraft makes up for a gap in an ArtCraft engine

The converters stand on the official ArtCraft engines. Where an engine cannot do something, or does it wrongly, we
sometimes fix it on our side. **Rule (22/11/2026): every time an official engine is updated, check this list first. If
the new release fixes a gap below, remove our workaround, so we never carry two things for the same problem.**

For each engine that is behind, `python tools/check_engines.py` prints the entries below that belong to it. For each one:
read the new release's notes, run the check named in the entry against the bare new engine, and if the gap is closed,
take the workaround out (code, tests, and the note here) in the same change that aligns the engine.

Heading format: `## <Engine>: <what we fix>` (the script reads it).

## FilmCraft: old-codec AVI (Microsoft Video 1 / CRAM) is imported but not decoded
- **The gap:** FilmCraft opens such a file without a word and exports a "Media unreadable" card instead of the pictures.
- **Our fix:** `vf-core/src/msvideo1.rs` decodes the AVI into an uncompressed one that FilmCraft reads; `film.rs`
  (`undecodable_codec`, `decode_old_avi`) routes to it, and refuses with a clear message any other codec FilmCraft names
  only by its four letters.
- **Check:** probe an old CRAM AVI with the bare engine (`filmcraft-cli probe`): if it names the codec in words and gives a
  pixel format, then export one frame as PNG and look: a real picture, not the red card, means the gap is closed. The
  gated test `real_old_codec_avi_converts_to_mp4` (`VOIDFLARE_TEST_CRAM`) must still pass without our decoder.

## FilmCraft: a clip with no sound exported as sound only gives a silent file
- **Our fix:** `film.rs` refuses it (`film.no_sound`) by probing for audio streams first.
- **Check:** export a video with no audio as WAV/MP3 with the bare engine: if it now fails by itself, drop the probe.

## PhotoCraft: PNG to ICO above 256 pixels
- **The gap:** the engine refuses an image larger than 256x256 for ICO ("exceeds the format maximum of 256x256").
- **Our fix:** `job::shrink_to_icon` resizes with the engine (`image.imageSize`) and tries again; `engine_compat` tests it.
- **Check:** convert a 600x300 PNG to ICO with the bare engine.

## SoundCraft: writes 24-bit whatever it reads, and only WAV, FLAC, AIFF
- **Our fix:** `routes::audio_depth` picks the bit depth that keeps the source's resolution; MP3 and M4A go through
  FilmCraft (`audio.rs`).
- **Check:** convert a 16-bit WAV to WAV with the bare engine and read the bit depth back; look at the release notes for
  MP3/M4A output.

## WordCraft: SVG pictures are dropped without a word
- **The gap:** an `<img>` holding an SVG is left blank and the conversion still succeeds (0.18.1 and 0.21.0). PhotoCraft does
  draw SVG, but only as pixels, and without the book's own fonts: not a document.
- **Our fix:** for a PDF, VectorCraft draws each EPUB page that is an SVG and `pdfmerge::put_drawings` puts it where
  WordCraft left a stand-in page (`vf-core/src/drawing.rs`, `ebook::with_drawings`). For Word and the other targets,
  and when VectorCraft is missing or fails, `epub.rs` (`svg_page`) reads the words and pictures.
- **Check:** convert an HTML page with an SVG `data:` image with the bare engine; if the drawing is in the PDF as text
  and shapes, hand it the pages as they are and drop `drawing.rs`, the stand-ins and VectorCraft from the app.

## VectorCraft: `@font-face` in an SVG is not read
- **The gap:** a drawing that names a font by the style sheet's name is written in a fallback font (0.24.1).
- **Our fix:** `drawing.rs` (`render`, `renamed_fonts`) hands the book's font files over through the `fontsFolder`
  setting and asks for each by the font's own family, slant and weight.
- **Check:** draw a page of the IDPF sample `sous-le-vent_svg-in-spine` with the bare engine: no "fonts that aren't
  available" warning means the renaming can go.

## WordCraft: `display:block` on text and `list-style:none` are ignored
- **The gap:** a `span` the style puts on its own line stays on the line before it (a subtitle after its title), and
  every list is numbered or bulleted, whatever the style says (0.18.1 to 0.21.0).
- **Our fix:** `vf-core/src/css.rs` reads the book's rules for these two, `markup.rs` (`Lines`, `is_unnumbered`) writes a
  `<br/>` or turns the list into plain blocks. EPUB only.
- **Check:** convert an HTML page with `.s{display:block}` on a `span` inside an `h1` and `ol{list-style-type:none}` with
  the bare engine and read the text back: two lines for the heading and no "1." means both gaps are closed.

## WordCraft: documents embedded in a Word file come out as their icon
- **The gap:** the engine draws an OLE object as its icon and drops the document inside (reported as storytold/wordcraft#5393).
- **Our fix:** `vf-core/src/embedded.rs` reads `word/embeddings/` and appends the embedded documents to the PDF.
- **Check:** convert a DOCX with an embedded PDF/DOCX/XLSX with the bare engine and see whether the content is in the PDF.

## GridCraft: European-formatted CSV, leading zeros and long numbers
- **Our fix:** `vf-core/src/sheet.rs` rewrites `;` CSV numbers and dates written the European way (`1.234,5`,
  `05/11/2026`), and keeps `00123` and numbers over 15 digits as text, before handing the CSV to the engine.
- **Check:** feed such a CSV to the bare engine and compare the cells it reads with what the file says.

## GridCraft: `convert` to PDF prints the active sheet only
- **The gap:** the other sheets of a workbook are dropped without a word (seen on 0.19.1 and 0.20.0).
- **Our fix:** `vf-core/src/sheet.rs` (`workbook_pdf`) prints a workbook with several sheets through
  `run --cmd file.print={"sheets":"all"}`; Numbers files and Excel files embedded in Word go the same way.
- **Check:** `gridcraft-cli convert` a three-sheet workbook to PDF and count the pages.

## GridCraft: a CSV printed to PDF keeps the default column width
- **The gap:** dates come out as `#######` and long numbers rounded or in powers of ten (0.19.1 and 0.20.0).
- **Our fix:** `vf-core/src/sheet.rs` (`csv_layout`) sets each column's width from its text and a number format for
  numbers of more than nine digits. `home.autofitColumnWidth` was not enough: it still rounds `1234567.89`.
- **Check:** `gridcraft-cli convert` a CSV with `2026-11-05` and `-98765432.15` to PDF and read the text.

## CADCraft: tilted block inserts
- **The gap:** inserts of blocks with a tilt come out in the wrong place (issue storytold/cadcraft#1158, still open on
  0.21.0): a real plan measured 1,014,000 units across instead of 130,000.
- **Our fix:** we build CADCraft ourselves with `vendor/cadcraft-tilted-insert.patch`.
- **Check:** when the official release fixes it, drop the patch and, if the font below is not needed either, use the
  official engine (`engines.json`).

## CADCraft: a missing narrow font is replaced by a wide one
- **The gap:** a font the PC lacks is drawn with the engine's own thin, wide letters, and words written in a narrow font
  run over one another (0.21.0).
- **Our fix:** PT Sans Narrow (`vendor/cadcraft-fonts`, OFL) is built into our CADCraft and `dwg.rs` (`STAND_IN`) asks for
  it through `CADCRAFT_FONTALT`.
- **Check:** export a drawing in `Myriad Condensed Web` with the bare engine: if the words keep the width of the original,
  drop the font.

## CADCraft: heavy PDFs, empty sheets, page not cut to the drawing
- **The gap:** coordinates with seven digits, every filled shape as triangles, every fine dash on its own: a real plan is
  77 MB, 33 MB after our pass (0.21.0). Layouts nobody filled in are printed as blank pages.
- **Our fix:** `vf-core/src/pdfslim.rs` rewrites the page content, tells the empty sheets and measures the ink, which
  `dwg.rs` cuts the page to. It also leaves out `8-4-4-4-12` codes when asked: that is an option, not a gap.
- **Check:** export a plan with filled shapes with the bare engine and compare the size before and after `slim_file`: under
  a fifth of difference, the rewriting can go (the ink box and the empty sheets stay).

## Not a fix, a wish
- **PdfCraft PDF to Word/PowerPoint:** the layout is poor for graphic documents (coloured boxes lost, text split). We
  decided on 22/11/2026 to wait for ArtCraft rather than build our own rebuild; look at each new PdfCraft release for it.
  (If we ever build one: text from `text_lines`, pictures from `page_images`, boxes read with `lopdf`; never a PDF made
  of page images.)
