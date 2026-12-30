# Changelog

All notable changes to SwapCraft (formerly voidflare) are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.11.5] - 2026-12-30

### Fixed

- Apps that came with the full download never showed *Update*: they stayed at their first version while the hub moved on. The pack list now carries the hash of each app's program, and an app that differs shows *Update* (and counts in *Update all*). Its engine stays inside the app, as in the full download.

## [0.11.4] - 2026-12-30

### Added

- **Vector Converter, a new app.** SVG, SVGZ, AI, EPS, DXF, EMF and WMF drawings become PDF, SVG, PNG (150 dpi) or DXF, from the app, the drop panel, the right-click menu and the command line. It runs on VectorCraft. A DXF keeps the drawing but not the sheet size, and its text is written as outlines in some formats; point entities of a DXF are left out.
- **Move the SwapCraft folder and it follows.** The drop bar notices, repairs the start with the computer, the Start menu and desktop shortcuts and the right-click menu, and starts again from the new place (same drive). With the bar off, or after a move to another drive, opening SwapCraft once does the same. A second copy of SwapCraft never takes over the links of one that is still there. The drop bar no longer keeps its own folder as current folder, which on Windows kept the folder from being renamed.

### Changed

- Engines: WordCraft 0.22.0, MailCraft 0.19.0, VectorCraft 0.27.0.

## [0.11.3] - 2026-12-24

### Changed

- **A new look for the dark and light themes.** Black keeps the black page and gets cards with a visible edge, a soft light in each app's colour and orbits in the drop panel. Light becomes warm paper with ink, with the app plates printed in each app's own colour. Small text is easier to read in both. The older dark grey theme stays as it was.
- The butterfly in the header stands on the page, without its black square (not in the dark grey theme).
- After a conversion the file's tile turns over and shows the new format.

## [0.11.2] - 2026-12-16

### Added

- **Favourites at the top of the hub.** Click the star beside an app's name to keep that app in a section of its own, above the others, in the order you chose them. Click it again to take it out. The choice is saved on your PC.
- **A "special" band on OCRoid's card:** it is part of SwapCraft, but it is developed on its own.

### Fixed

- **Older versions can be chosen in the release notes.** The list on the left kept jumping back to the top while it was being scrolled.

## [0.11.0] - 2026-12-16

### Added

- **OCRoid, a new app and a new engine of our own.** It reads the text of scans and photos of documents, accented letters included, and writes a text file or a searchable PDF. The words go invisibly over the pages: the scan is not compressed again and looks the same.
- **Hide the identification codes (DWG to PDF).** An option that leaves out the long codes some programs write on every block of a drawing. It is off unless you tick it.
- **Release notes in the hub.** After an update the hub shows once what changed, version by version. Click the version number at the bottom of the window to open it again. The text is inside the program: nothing is read from the internet.

### Changed

- **OCR in PDF Tools, in the recipes and in the MCP tools uses OCRoid** instead of PdfCraft, which reads English only. Turned pages are read too, and pages that already have text are left alone.
- **Much lighter PDFs from drawings.** Shapes and dashed lines are written in a shorter form: a real plan of 77 MB becomes 33 MB, opens faster and looks the same.
- **Empty sheets of a drawing are skipped**, and the log says how many.
- Engines updated: CADCraft 0.21.0, WordCraft 0.21.0, MailCraft 0.18.0, VectorCraft 0.25.3.

### Fixed

- **Drawings with tilted blocks come out whole.** In some DWG files a few blocks landed far away from the rest, so the plan became a small spot on a huge page.
- **Readable words in drawings that use a narrow font your PC does not have.** They were drawn with wide letters that ran over one another. A narrow font now stands in, and the log names it.
- **The whole-drawing page is cut to what is drawn on it**, with nothing left out at the edges.
- **Whole button names on the drop bar**, in all five languages: the longer ones were cut.
- **The drop bar picks up an update at once.** After the hub updated itself, the drop bar that was already running stayed the old version until the next sign-in, so a fix to the bar seemed not to have arrived. The new version now restarts a drop bar that is still running the old one.

### Known limits

- On Macs with an Intel processor OCRoid does not run; there, the OCR in PDF Tools still uses PdfCraft (English only).
- OCRoid is made for printed documents: handwriting and complex tables are not read well.

## [0.10.2] - 2026-12-15

### Fixed

- **The drop bar no longer gets in the way of the desktop.** While you drag files, a drop used to be impossible on the strip of the screen where the bar is drawn. Now, wherever there is no button, the bar thins out like smoke around the files you are dragging and the desktop shows through, and a drop there reaches whatever is below (the desktop, a folder, a window). The bar is untouched around its buttons.

### Added

- **Hide bar.** A button under the formats on the drop bar. Rest on it for a second and a half while dragging (a progress bar fills) and the bar goes away until you let go. Dropping files on it does the same and copies nothing.

## [0.10.1] - 2026-12-13

### Added

- **Signed updates.** The hub installs a new hub or app only if the release's list of checksums is signed with the project's key, with no option to skip the check. From this version on, an unsigned release is refused.
- **Going back.** `swapcraft-cli rollback` puts back the hub that the last update replaced, `swapcraft-cli rollback <app-id>` does the same for one app. It works for updates made by this version or later.

### Changed

- The MCP tools are now called `swapcraft_*` and the server introduces itself as `swapcraft`. The old `voidflare_*` names still answer, so scripts keep working; an assistant that asks permission per tool name will ask again.
- New installs keep their settings in a `swapcraft` folder. An existing `voidflare` folder stays in use as it is: nothing is moved.
- Every `VOIDFLARE_*` environment variable can also be written `SWAPCRAFT_*`.

## [0.10.0] - 2026-12-11

### Added

- **Smaller photos.** In the Image Converter, "Longest side at most" resizes pictures larger than the size you choose, keeping their proportions. Together with the quality slider (JPG and WebP) it makes photos light enough to send. Smaller pictures are left as they are.

### Changed

- **Licence**: from this version SwapCraft is distributed under GPL-3.0-or-later (before: MIT or Apache-2.0). Every package now carries the LICENSE file.
- Newer ArtCraft engines: PhotoCraft 0.24.6, MailCraft 0.17.1. WordCraft and VectorCraft stay where they were: their newer releases break the drawn pages of an EPUB.

## [0.9.4] - 2026-12-10

### Added

- **OGG (Vorbis)** as an output of the Audio Converter, and "Sound only · OGG" in the Video Converter. The Vorbis encoder is compiled into SwapCraft (libvorbis with aoTuV): no extra engine to download.
- **WebM (AV1 + Vorbis)** in the Video Converter. FilmCraft hands over the pictures and the sound, SwapCraft encodes them with rav1e and writes the WebM itself. It is slow: a few frames per second on a normal PC, so it suits short clips best.
- **Data files**: JSON, YAML, TOML and CSV convert into each other from the hub, the command line and the MCP server. CSV cells that start with `=`, `+`, `-` or `@` get a `'` in front, so a spreadsheet does not run them as formulas.
- **A format per file**: in the apps with several output formats, select some files in the list and pick another format just for them; the list shows it next to each name.

### Changed

- Newer ArtCraft engines: PhotoCraft 0.24.4, FilmCraft 0.21.1, MailCraft 0.17.0. WordCraft and VectorCraft stay where they were: their newer releases break the drawn pages of an EPUB.

### Fixed

- **A graphics driver that crashes no longer stops SwapCraft for good.** If the hub or an app closes before showing its window (a driver fault, as Intel's Vulkan driver did on a UHD 620), the next start draws with OpenGL instead of Direct3D 12, and keeps the way that works.

## [0.9.3] - 2026-12-03

### Added

- **Simultaneous downloads.** In the settings you choose how many apps are installed or updated at once: 1 (the default) to 4, or no limit. The others wait their turn, each with its own Cancel, and "Cancel all" stops every download. INSTALL and UPDATE can be pressed while another download is running.

### Changed

- **New settings screen**, in groups with switches.
- The cards of the E-book Converter and the Mail Converter name their second engine.
- GIFs made from a video are at most 640 pixels on the long side, at 12 frames per second, so they weigh a fraction of what they did.
- The Video Converter no longer preselects ProRes for an MP4 you want to keep as an MP4: the file grew many times over.
- Error messages say in plain words what is wrong (an empty file, a password, a damaged file), in your language, in the hub and the apps.
- A download that fails or is cancelled now stops only that app: the others in line go on.
- Newer ArtCraft engines: WordCraft 0.19.1, GridCraft 0.20.0, DeckCraft 0.20.0, PdfCraft 0.23.2, SoundCraft 0.21.0, FilmCraft 0.21.0, MailCraft 0.16.0, VectorCraft 0.25.2.

### Fixed

- A workbook with several sheets becomes a PDF with all of them, not only the active one; Numbers files and Excel files embedded in Word documents too.
- A CSV turned into PDF no longer shows `#######` for dates, or long numbers rounded or in powers of ten.
- The drop bar did not appear when you dragged from a File Explorer window that was not the active one.
- The drop bar, its queue card, tray menu and notifications were in Italian for everyone: they now follow the language chosen in SwapCraft (English, Italian, Spanish, French, German).
- Format names in the apps' menus that stayed in English are translated.

## [0.9.2] - 2026-11-29

### Changed

- The E-book Converter now carries a second engine, VectorCraft, for those drawn pages: its download is much larger than before.

### Fixed

- EPUB books: a subtitle the book puts on its own line no longer ends up on the title's line, and lists the book shows without numbers (a contents page, usually) are no longer numbered.
- EPUB books whose pages are SVG drawings convert instead of saying they have no readable text. In a PDF each of those pages is drawn as it is, with the book's own fonts, by VectorCraft; in Word, text and EPUB files their words and pictures are kept.
- Right-click on several files: two of them handed over at the same instant can no longer overwrite each other.

## [0.9.1] - 2026-11-27

### Added

- **Links inside e-books.** In a PDF or Word file made from an EPUB, the table of contents, notes and cross-references take you to the right place.
- **The book's own look.** Centring, indents, spacing and text sizes from the book's style sheet are kept.

### Fixed

- A book's own sections no longer start a new page each, so a title page or a table of contents stays together.
- The hidden page-number list and landmarks are no longer printed as pages of numbers, and the table of contents is no longer numbered a second time.
- The book's cover comes first, also when it is drawn with SVG, and no title page is added in front of it.
- EPUB files that write their package with an `opf:` prefix open instead of saying they have no reading order.

## [0.9.0] - 2026-11-26

### Added

- **Install all.** With two or more apps missing, one button downloads and installs them one after the other, with their engines; resting on it says how much that is. When SwapCraft is minimized or behind another window, a notification says which app has been installed.

### Changed

- **A tidier folder (Windows).** `SwapCraft.exe` stays on top; the command line, the drop bar and the drag-and-drop DLL move into `bin\` the first time the new hub starts. If a script or an MCP client names `swapcraft-cli.exe` by its path, point it to `bin\swapcraft-cli.exe`.

### Fixed

- In a narrow window the search box gives way to "Update all" instead of lying under it.

## [0.8.3] - 2026-11-25

### Added

- **A notification for each app updated.** When SwapCraft is minimized or behind another window, a system notification says which app has been updated, or that its update failed. With "Update all" there is one per app.

### Fixed

- **Updates stopped while the window was minimized.** "Update all" finished the app it was on and waited for the window to come back before starting the next one.

### Changed

- PdfCraft 0.22.0 and MailCraft 0.15.0.

## [0.8.2] - 2026-11-24

### Added

- **One PDF from many files, from the drop bar.** Drag two or more files that can become a PDF and rest on "PDF" for a second: a small choice opens beside the bar, "one PDF" (every file is converted, then merged in the order of the file names, one bookmark per file, saved beside the first file as `<first name> +N.pdf`) or "separate PDFs" (what a plain drop did before, still instant). For pictures, whose PDF sits behind "More", the same choice opens from the PDF entry of that list.

## [0.8.1] - 2026-11-23

### Fixed

- **The drop bar was missing after updating from 0.7.x.** The updater of 0.7.x only knew the hub, the command line and the drag-and-drop DLL, so a hub brought up to 0.8.0 from the app itself had no `swapcraft-tray` beside it, and neither the drop bar section in the settings nor the third welcome step appeared. The settings now show the section when the program is missing, with a "Download the drop bar" button: it fetches the latest release's hub ZIP, checks its SHA-256 and puts only `swapcraft-tray` next to the hub (nothing else is touched, and only when you click). Updating from 0.8.0 to 0.8.1 also brings it, since the 0.8.0 updater already carries the drop bar. If you prefer to do it by hand, unzip `swapcraft-hub-0.8.1-windows.zip` over the SwapCraft folder.

## [0.8.0] - 2026-11-22

### Added

- **A drop bar on the screen edge (Windows and Linux).** Drag a file or several in the file manager and a bar slides in from the edge of the screen you are on, offering the formats the files can become (only those every file can take, never the format a file already has, and dimmed when its engine is not on the PC). Drop on one and the conversion starts, with the result beside the original and nothing overwritten; "More…" opens the full list. A queue runs one file at a time; a notification-area icon opens the queue card (what runs, waits, is done or failed, and why), and a notification at the end opens the result in its folder. While files convert a soft orange glow runs along the screen edges and turns green when they are done (red, and still, if one failed). It costs nothing at rest: no polling, no timers. On Windows it is `swapcraft-tray.exe`, on Linux `swapcraft-tray` (X11).
- **A welcome in three steps on the first start:** the Start menu entry, a desktop shortcut, then the drag and drop functions (the right-click menu and the drop bar, which starts with the computer). People who already saw the old welcome get the last step once. The settings have a section to turn the drop bar on and off.
- **Old AVI videos convert.** Videos made with Microsoft Video 1 (fourcc `CRAM`, `MSVC`, `WHAM`; common in screen recordings and clips from the 1990s and early 2000s, and in some medical devices) could not be read by FilmCraft, which exported a red "Media unreadable" picture instead. SwapCraft now decodes them itself (8-bit palette and 15-bit) and hands the engine a file it reads.

### Changed

- **A video the engine cannot decode is refused, not converted.** Any other codec FilmCraft does not know now stops the conversion with a message that names the codec, instead of writing a valid video that only shows "Media unreadable".
- The programs of SwapCraft now update together: the update replaces `swapcraft-tray` along with the hub.

### Known limits

- The drop bar is not in the macOS build yet.
- On Linux the drop bar needs an X11 session (or XWayland with an X11 file manager); the glow needs a compositing window manager (Cinnamon, GNOME, KDE have one), and the icon needs a notification area.
- The sound of an old AVI is carried over only when it is plain PCM; otherwise the video comes out without sound. A video that would need more than 8 GB of disk space once decoded is refused.

## [0.7.2] - 2026-11-21

### Added

- **Apple Numbers files (`.numbers`).** Excel to PDF, the hub, the command line, the MCP server and recipes now take a Numbers spreadsheet and write Excel, PDF or CSV (one CSV per table). What comes across: the exact values, number formats (currency, percentages, dates), fonts, colours and fills, alignment, merged cells, column widths and row heights, frozen header rows, conditional styles, the formulas (a formula stays a formula, also between tables) and the charts. When Excel would calculate a formula differently from Numbers, the cell keeps Numbers' value and carries a note. The file is read by SwapCraft itself, no Numbers needed. A Numbers file that iCloud has not downloaded to the PC (an empty file) gets a message that says so.
- **iPhone photos (`.heic`, `.heif`) in Image Converter.** They open with their colour profile and EXIF data and become any picture format or PDF. Read only: SwapCraft does not write HEIC.
- **SwapCraft for macOS**, one universal build for Apple silicon and Intel, in the same release as Windows and Linux. The programs are not signed by Apple, so the first start needs System Settings > Privacy & Security > Open Anyway.

### Known limits

- Numbers: the lines between rows do not come across, the title of a chart is not read, and a 3D chart becomes flat.
- Numbers to PDF writes numbers with American separators (`5,307.32`); the Excel file does not.
- Pages and Keynote files are not read yet.

## [0.7.1] - 2026-11-16

### Added

- **MP3 and M4A in Audio Converter.** SoundCraft writes only WAV, FLAC and AIFF; MP3 (320 kbps) and M4A (AAC) are now written by FilmCraft, the engine Video Converter brings, so they need Video Converter installed beside it (the app says so when it is not). A new setting brings every MP3 or M4A to the same loudness (-16 LUFS), for podcasts and playlists. Also from the hub, the command line and the MCP server.
- **MP3 from a video.** Video Converter, the hub and the command line can take a video's sound as MP3.
- **Excel to PDF also writes Excel and CSV.** A workbook becomes one CSV per sheet, beside it and named after the sheet (`Budget - January.csv`); GridCraft alone wrote only the sheet that was open and left out the others without a word. Also from the hub, the command line, the MCP server and recipes (a recipe keeps all the sheets in one folder).

### Changed

- **CSV files from a European Excel are read as meant.** Excel in Italian, Spanish, French or German saves CSV files with `;`, a decimal comma and day-first dates. Such a file used to give numbers as text (`12,5`) and 5 November read as 11 May. Now a column whose values are all numbers or all dates becomes numbers or dates; a column with anything else in it is left as written. This applies to every conversion of a CSV: to PDF and to Excel.
- **Codes keep their leading zeros.** In any CSV, a value like `00123` (a postcode, an article code) stays text instead of becoming 123, and a number longer than 15 digits (a card or account number) stays text instead of losing its last digits.

## [0.7.0] - 2026-11-15

### Added

- **Mail Converter**, a new app. E-mail messages (`.eml`), mailboxes (`.mbox`) and Outlook data files (`.pst`) become a PDF with one bookmark per message, single `.eml` messages, or a mailbox; from a `.pst` also its calendar (`.ics`) and contacts (`.vcf`), with no Outlook needed. A `.pst` gives one file per mail folder (Inbox, Sent Items…), in a folder named after it. Each message's page starts with who sent it, to whom, when, and its attachments. Pictures stored on the internet are never downloaded (the page says how many were left out), pictures carried inside the message are shown, and scripts and hidden blocks go. A signed message says on its page that the signature is not kept in the PDF; an encrypted one says it could not be read. The messages are read by SwapCraft itself; WordCraft lays out the PDF; [MailCraft](https://github.com/UCS-Care-Group/mailcraft) 0.13.0 opens the `.pst` files and comes inside the app. A `.pst` protected by a password makes the app ask for it, and a wrong one asks again; on the command line the password goes in the `MAILCRAFT_PST_PASSWORD` environment variable. Also from the hub, the command line and the MCP server.

### Changed

- **Bookmarks in merged PDFs show again.** A PDF joined from several parts (DWG sheets merged, documents attached inside a Word file, a mailbox) could have its bookmarks written but not linked to the document, so no PDF reader showed them (seen on a mailbox of 74 messages). They are now always linked, and each opens the first page of its part.
- **Newer engines.** WordCraft 0.18.1, GridCraft 0.19.1, DeckCraft 0.18.1, PdfCraft 0.21.1, PhotoCraft 0.23.1, SoundCraft 0.20.1 and FilmCraft 0.20.1, each tested against our apps before being bundled.
- **The command line no longer ends a password error with `job.password_hint`.** That hint belongs to the apps' password field; the command line printed its bare name.
- **A picture larger than 256 pixels becomes an icon.** An ICO holds at most 256x256, and PhotoCraft refused anything bigger; the picture is now scaled down to 256 on its longer side, proportions kept, in the app, the hub and the command line. Smaller pictures are untouched.
## [0.6.0] - 2026-11-11

### Added

- **SwapCraft for Linux** (64-bit, x86_64). The hub and all nine apps run on Linux, with the official Linux builds of the ArtCraft engines at the same versions as on Windows (CADCraft built from source with our patch, as on Windows). Download `swapcraft-hub-<version>-linux-x86_64.zip`, unzip it and run `swapcraft`, then install the converters you need from their cards; or take `swapcraft-<version>-linux-x86_64.zip`, which has everything in one file. Settings can put SwapCraft in your applications menu and on the desktop. Your settings and recipes are kept in `~/.config/voidflare`. The command line (`swapcraft-cli`) and the MCP server work as on Windows. Built on Ubuntu 22.04, so it needs a system at least that recent (Linux Mint 21 or newer, for example).
- **Convert with SwapCraft in Nemo**, Linux Mint's file manager. In Settings, *Right-click menu* adds the entry: right-click one or more files, choose Convert with SwapCraft, then pick a format, a recipe or an app. *Convert here with SwapCraft* sits on the empty space of a folder: copy files with Ctrl+C, open the destination folder, right-click its empty space and choose it, and the results land there. The names are in all five languages. Nemo has no way to add to the menu of a drag with the right mouse button, so that stays a Windows File Explorer feature.
- **A picture can become a PDF.** PNG, JPG, TIFF, BMP, GIF, WebP and the other picture types become a PDF with one page the size of the picture, from the hub, the right-click menus, Convert here, the command line and recipes. A recipe that starts with OCR, shrink, merge, split or extract now takes pictures too: *Scans to searchable PDF* works on a photo of a page, and *Report pack* on a folder of pictures makes one PDF with a page for each.
- **Text, web pages and Markdown can become PDF and Word** (before, only EPUB) from the hub, the menus and the command line. Plain text keeps its line breaks and has no title page.
- **A file with no extension is recognised by its content** (text, PDF, Office files, EPUB, pictures, audio, video, DWG), which matters on Linux, where editors save a note as `notes`. When it cannot tell, it says so instead of "nothing to convert".
- **A progress card** for what you start from the right-click menu, in the bottom right corner: the butterfly, *Converting 3 files to PDF…*, a thin bar, then *Done: 3 PDF in Exports* with *Open folder*. It closes by itself after a few seconds; if a file failed it stays, with *Details*.
- **Cancel stops the engine at once**, also in the middle of a long video, and leaves no half-made file.
- **One SwapCraft at a time.** Starting it again brings the open window forward, and files dropped on the program or sent with *Open with* arrive in it.

### Changed

- **SwapCraft 0.5.0 did not start on some Windows PCs.** With certain Intel graphics drivers (seen with an Intel UHD 620, driver 31.0.101.2135), it crashed inside the driver's Vulkan code before showing a window. It now draws with Direct3D 12 only, which every Windows 10 and 11 has. The `WGPU_BACKEND` environment variable still overrides it.
- **Audio keeps the quality of the file it comes from** when converted from the hub, the menus and the command line: 16-bit files and MP3 or OGG stay 16-bit instead of becoming 24-bit.
- **Language and appearance are chosen with buttons** in Settings, not drop-downs, and the change shows at once. A message already on screen follows a change of language, and the File Explorer menu is written again in the new language.
- **Windows open centred and inside the screen.** In the apps, the log is above the Convert and Cancel buttons, which no longer jump when a run starts. The format offered first is no longer the one the file already is (PNG to PNG, EPUB to EPUB). *Add files* now says when every picked file was refused, as dropping did.
- **Smaller things:** *Check for updates* shows *Checking…* long enough to be seen; Grid or List and the sort order are remembered; a long message in the footer is cut with … instead of covering the update controls; a very long file name is shown on one line; a result next to a name near the 255-byte limit gets its number without failing; a file that is not a DWG says so instead of "unsupported file type"; an error from an engine no longer starts with a second "error:"; `swapcraft-cli <command> --help` prints the help and `swapcraft-cli engines` lists all eight engines.
- **On Linux, results are created with the permissions of your other files**, not readable by you alone, so a shared folder or a network share shows them to the group.
- **The ArtCraft engines:** DeckCraft 0.18.0 and FilmCraft 0.20.0 (both released on 11 November 2026, mostly hardening against damaged files), the others unchanged.

### Known limits

- On Linux, the menu entries are for Nemo only; other file managers do not show them, and there is no right-mouse-button drag.
- When only the sound of a video is taken, FilmCraft 0.20 writes stereo even if the source sound is mono.
- Not yet checked on a real File Explorer after these changes: the right-click menu and the drag with the right mouse button on Windows (they were last checked with 0.5.0), and on one test PC, apps opened from the hub were seen to start minimized, with the cause not confirmed; if it happens, use the taskbar button.

## [0.5.0] - 2026-11-10

### Changed

- **SwapCraft is now the name of the files too.** The first time the new hub starts, it renames itself from `voidflare.exe` to `SwapCraft.exe` and the command line from `voidflare-cli.exe` to `swapcraft-cli.exe`, replaces a `voidflare.lnk` Start menu shortcut with `SwapCraft.lnk`, writes the File Explorer menus again for the new name, and tells you once. Your settings, recipes and the `%APPDATA%\voidflare` folder stay as they are. Windows ties a pin to the file name, so if you had pinned it to Start or to the taskbar, pin it again from there. **If you added the MCP server to an AI assistant by hand, change its path to `swapcraft-cli.exe`** (the tool names stay the same).
- **A new look.** A black theme is now the default for everyone, and you can switch to Same as Windows, Dark or Light in Settings. The text is set in Inter and IBM Plex Mono, the hub has a new butterfly icon, and an app's card lights up in that app's colour under the pointer. The torch light and the dot grid are gone.
- **Format names are translated.** Names such as *PDF · sheets, merged* or *PNG pictures* now follow your language in the hub, in Recipes and in the File Explorer menus. The command line and the MCP server keep the English names, so scripts do not change.
- **The ArtCraft engines are updated to the latest releases:** WordCraft 0.17.0, GridCraft 0.18.0, DeckCraft 0.17.0, PdfCraft 0.20.0, PhotoCraft 0.22.0, SoundCraft 0.19.0 and FilmCraft 0.19.0. Among the engines' own fixes: WordCraft opens encrypted `.docx` files again and keeps non-Unicode paths on the command line, and PdfCraft keeps ruled tables when it exports a PDF to Word. Each engine passed the engine test with the bundled copy and the installed one.

### Added

- **SwapCraft on the desktop.** Settings has a button that puts a SwapCraft shortcut on your desktop, and takes it away again.

## [0.4.1] - 2026-11-08

### Added

- **Convert here, by dragging.** Drag files with the right mouse button and drop them on a folder: next to *Copy here* and *Move here*, File Explorer now offers *Convert here with SwapCraft*, with the conversions and recipes that fit every dragged file. The results go to the folder you dropped on, and the originals stay where they were. It comes with the right-click menu (Settings > Right-click menu), for your Windows user only, and removing that menu removes this too. It works on Windows 11 without *Show more options*, because the drag menu is still the classic one. A hub that already has the right-click menu adds it by itself the first time it starts.

### Changed

- **The converter is now called SwapCraft, by voidflare.** voidflare stays the name of the maker and of its other programs; this one is SwapCraft. The repository moves to `github.com/Flaeren/swapcraft` (the old address keeps working) and the website to `swapcraft.voidflare.app`. The hub, its window, the Start menu entry for new installs and the File Explorer menus (*Convert with SwapCraft*) use the new name; a menu you added earlier is renamed by itself the first time the hub starts. File and folder names stay as they were, so nothing you installed moves: `voidflare.exe`, `voidflare-cli.exe`, the `%APPDATA%\voidflare` folder, the MCP tool names, and a Start menu shortcut you already have (renaming it would undo your pin).
- **The ArtCraft engines are updated to the latest releases:** WordCraft 0.16.0, GridCraft 0.17.0, DeckCraft 0.16.0, PdfCraft 0.19.0, PhotoCraft 0.21.0, SoundCraft 0.18.0 and FilmCraft 0.18.0. They bring the engines' own fixes, among them stricter checks on damaged or hostile files (PdfCraft encryption and JBIG2 images, PhotoCraft PSD and EXR memory limits, FilmCraft AVI, MP4 and DNxHD). Each passed the engine test with the bundled copy and the installed one.

## [0.4.0] - 2026-11-06

### Added

- **Recipes.** A new RECIPES tab in the hub: name a chain of steps (convert, merge into one PDF, shrink, OCR, split, extract pages) and run it on files in one go, for example *DWG to PDF sheets, merge everything, make it smaller*. Each step is something the apps already do, so the result is the same as doing the steps by hand; the files in between stay in a scratch folder and only the last ones are saved, next to the first file or in a folder you choose, with a name you choose (`{name}`, `{folder}`, `{recipe}`), never over an existing file. The tab shows which file types a recipe takes and says when no type can go through its steps. Three example recipes are there on the first start. When you drop a file, the recipes that take it are offered under the formats.
- **Right-click menu in File Explorer** (Settings > Right-click menu): *Convert with voidflare* on every type voidflare converts, with that type's conversions, the recipes that take it, and *Open in* the app with all the options. With several files selected they are converted together, in one small window that shows the progress and opens the folder at the end. It is added for your Windows user only, no administrator needed, and removing it takes away everything it added. On Windows 11 it is under *Show more options*: the short menu only takes signed, packaged apps. `voidflare.exe --add-menu` and `--remove-menu` do the same from a script.
- **Recipes from the command line and the MCP server:** `voidflare-cli recipes` lists them, `voidflare-cli recipe "<name>" <files or folders>` runs one; the MCP server has `voidflare_recipes` and `voidflare_recipe_run`, and a recipe that saves to a fixed folder may only do so inside the folders the server was allowed.

### Changed

- **The hub's torch light is off by default.** The dots still swell and part around the pointer; the glow under it and on the borders can be turned back on in Settings > Appearance (*Torch light under the pointer*).
- **The ArtCraft engines are updated to the latest releases:** WordCraft 0.15.2, GridCraft 0.16.1, DeckCraft 0.15.1, PdfCraft 0.18.2, PhotoCraft 0.20.2, SoundCraft 0.17.1 and FilmCraft 0.17.1. Most are the same code as before, released again with signed programs; WordCraft 0.15.1 and PdfCraft 0.18.1 also bring fixes (Word import, smaller pictures under masks when shrinking a PDF). Each passed the engine test with the bundled copy and the installed one, and a real 127-page book and a spreadsheet were converted with the new bundled engines.

## [0.3.5] - 2026-11-03

### Added

- **The hub speaks your language.** The hub's own texts (the cards, the drop panel, the footer, the settings and the welcome dialog) are now in English, Italian, Spanish, French and German, following the language chosen in the settings; the change shows at once in the hub, and in the converter apps the next time they start. The translations have not been reviewed by native speakers yet; the names of the Windows menu entries in the pinning instructions are written from memory.

### Changed

- **The ArtCraft engines are updated to the latest releases:** WordCraft 0.15.0 (was 0.12.0), GridCraft 0.16.0 (0.13.0), DeckCraft 0.15.0 (0.12.0), PdfCraft 0.18.0 (0.15.0), PhotoCraft 0.20.1 (0.19.0), SoundCraft 0.17.0 (0.16.0) and FilmCraft 0.17.0 (0.16.0). Each passed the engine test (one real conversion per engine, with the bundled copy and with the installed one) and is now on the list of versions an app may reuse from your PC.

## [0.3.4] - 2026-11-03

### Fixed

- **Word to PDF no longer loses the documents embedded in a Word file.** A PDF, Word, Excel or PowerPoint file inserted with *Insert > Object* (typically inside a table) was drawn as its small preview picture and the document inside was lost. Their pages are now read out of the file and added at the end of the PDF, one bookmark each, and the log says how many. Objects that cannot be read (old binary Office files, linked files) stay as a picture and are counted in the log.
- A relative file name on the command line (`voidflare-cli convert file.docx --to pdf`) failed, because the engine looked for it in its scratch folder.

## [0.3.3] - 2026-11-03

### Added

- **Choose the appearance in the settings:** *Same as Windows* (as before, and still the default), *Dark* or *Light*. The hub changes at once; the converter apps use the same choice the next time they start.
- **Drag and drop now shows itself.** While files are dragged over an app, a veil with a border and "Drop the files here to add them" says where to let go; files that cannot be added (a type the app does not read, or already in the list) are now reported instead of silently ignored. Applies to every converter app, PDF Tools and DWG to PDF included.

### Changed

- The messages about the Start menu shortcut now say what it does: voidflare is added to the *list of all apps*, and pinning it to the Start menu (or the taskbar) is a step Windows leaves to you, with the exact clicks written in the welcome dialog, after adding, and in the settings.

## [0.3.2] - 2026-11-02

### Added

- **UPDATE ALL** in the hub's toolbar (shown when two or more installed apps have an update): updates them one after the other; a failed or cancelled update stops the rest.

### Fixed

- **The Start menu shortcut could be reported as added when it was not there.** The hub now asks Windows for the real Start menu folder (it can be redirected on office PCs) instead of assuming one, shows where the shortcut was put, looks again two seconds later and says so if it has been removed (by security software or a policy), and has a *Show it* button that opens the folder with the shortcut selected.

### Changed

- voidflare now has a tagline: *Craft your conversion, always offline.* It is on the website, at the top of the README and in the hub's header.

## [0.3.1] - 2026-11-02

### Added

- **A welcome dialog on the first run** asks whether to add voidflare to the Start menu (it is asked once, and never again whatever you answer). Windows does not let a program pin itself to the taskbar, so the dialog says how to do that last step by hand: right-click the icon in the taskbar and choose *Pin to taskbar*.
- **A settings window**, behind the gear in the top right corner of the hub: the language of the converter apps, the update check, the Start menu shortcut (add, remove, or repoint it if the folder was moved) and a link to the folder where the few settings are kept. Installed apps are still removed from their own card (*Remove*).

### Changed

- **English is the default language.** The apps no longer follow the language of Windows: they speak English until you choose another one in the settings, and then every app uses that choice. (PCs that relied on the Windows language switch back to English once; pick it again in the settings.)

## [0.3.0] - 2026-11-02

### Added

- **A command line and an MCP server for AI assistants.** `voidflare-cli.exe` sits beside the hub: `voidflare-cli formats` lists what converts to what, `voidflare-cli convert <file> --to <format>` converts one file (`--json` for scripts), `voidflare-cli engines` says which engines were found. `voidflare-cli mcp` is a Model Context Protocol server on stdin/stdout, so an assistant such as Claude can convert files, merge, split, extract, shrink and OCR PDFs, and read file information, with the same engines and the same results as the apps. It may only touch the folder it was started in plus each `--allow <folder>` you name (`--allow-all` lifts that, and has to be asked for by name); paths are resolved first, so `..` and links cannot lead out. It updates together with the hub.
- **Image Converter** (PhotoCraft): PNG, JPG, WebP, TIFF, BMP, GIF, ICO, TGA, PSD and more in; PNG, JPG (with a quality slider), WebP, TIFF, BMP, GIF, ICO, TGA and PSD out; one image or a folder.
- **Audio Converter** (SoundCraft): MP3, OGG, M4A, AAC, FLAC, WAV, AIFF and more in; WAV, FLAC or AIFF out, at 16-bit, 24-bit or 32-bit float, with 44.1 kHz resampling and volume normalising. SoundCraft cannot write MP3 or OGG.
- **Video Converter** (FilmCraft): MP4, MOV, MKV, WebM, AVI, MPEG, MXF and more in; MP4 (H.264, good quality or small file), ProRes MOV, animated GIF, or just the sound as WAV, AAC (M4A) or FLAC; *half size* and *remove the sound* options. A clip without sound says so instead of writing a silent file. H.265 is not offered: FilmCraft writes it only through an NVIDIA hardware encoder.
- **E-book Converter**, written in Rust: EPUB and Kindle books (AZW3, AZW, MOBI, PRC) to EPUB, text, HTML (one page, pictures inside), PDF or Word; text, HTML, Markdown and Word files to EPUB. Books **with DRM are refused with a clear message**; nothing here removes copy protection. WordCraft is used only for PDF and Word. Checked on a real book published in both formats: the text read from the AZW3 and from the EPUB differs by one word in 33,441.
- The hub's drop panel offers the new conversions for the new file types.

### Changed

- **The hub now really upgrades itself.** *UPDATE NOW* downloads the new hub, checks its SHA-256, replaces the running `voidflare.exe` (and `voidflare-cli.exe` beside it) and restarts it, instead of only saving a ZIP in Downloads. A bad or tampered file changes nothing. Only the hub and its command line are replaced; installed apps stay as they are and update from their cards. The old hub is parked as `voidflare.old.exe` and removed at the next start. (A 0.1.0 or 0.2.0 hub still only downloads: update those once by hand.)

### Fixed

- The hub reported itself as version 0.1.0 (its own `Cargo.toml` still said so). It now takes its version from the one place every program takes it from, and `release.ps1` refuses to build a release if any program says another version or the changelog has no section for it.

## [0.2.0] - 2026-11-01

### Added

- **Install only what you need.** The hub is now a small download (about 7 MB). Each app is its own pack: *Install*, *Update* and *Remove* on its card, with a progress bar and *Cancel*. The card says before you click what will be downloaded and how much. Every pack is checked against the release's `SHA256SUMS.txt` (and the pack list `manifest.json` is itself listed there) before it is installed; a failed or cancelled install leaves the previous one untouched.
- **No duplicate engines.** If your PC already has an ArtCraft engine (WordCraft, GridCraft, DeckCraft, PdfCraft) in a version we have tested (`src/engine-compat.json`), the app uses it and does not download a second copy. Any other version gets our own tested copy. The first tested versions are WordCraft 0.12.0 and 0.13.2, GridCraft 0.13.0 and 0.14.2, DeckCraft 0.12.0 and 0.13.1, PdfCraft 0.15.0 and 0.16.1. DWG to PDF always brings its own CADCraft.
- If ArtCraft updates after you installed an app, the card shows *Engine untested* with a *Bundle engine* button, or *Reinstall* if the engine is gone.
- `cargo test -p vf-core --test engine_compat` runs one real conversion per engine with the pinned copy and the installed one, and prints the matrix behind that list.
- The hub updates itself from the small hub ZIP instead of the full bundle.

### Changed

- A release now carries: the full bundle (`voidflare-<version>-windows.zip`, same name and layout as before, for a PC without a network and for 0.1.0 hubs), the hub alone (`voidflare-hub-…`), one ZIP per app and per engine (`voidflare-app-…`, `voidflare-engine-…`), `manifest.json` and `SHA256SUMS.txt`.
- The website offers the hub and the full bundle side by side, each with its SHA-256.
- The hub's cards are taller, the list view no longer overlaps its columns, and the footer no longer draws over itself in a narrow window.

## [0.1.0] - 2026-10-30

First public release. The programs are not code-signed.

### Added

- The hub with a drop panel: drop or choose a file, then pick the format it should become.
- Five apps: Word to PDF, Excel to PDF, Slides to PDF, PDF Tools, DWG to PDF, each with its own engine.
- English, Italiano, Español, Français and Deutsch.
- The Journal-style torch and dot grid in the hub.
- Updates from GitHub: the hub checks the latest release once at start (switch it off with *AUTO-CHECK* in the footer) or when you click *CHECK FOR UPDATES*, and downloads the ZIP into Downloads after checking its SHA-256 against `SHA256SUMS.txt`. It never installs anything by itself.
- The website at [voidflare.app](https://voidflare.app).
