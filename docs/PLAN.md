# Gromit Reader: plan

## Stack

The app is built on **Tauri 2**: a Rust core with a Svelte 5 + TypeScript UI running in WebView2, and SQLite for storage.

- **It's the same stack the related projects use, so we can reuse their code.** Hoshi Reader Desktop is Tauri + Svelte, chidoripop is Rust on WebView2 (through wry), and hachidori-relay is a Rust library.
- **WebView2 is Chromium, so the hard rendering is already done.** Vertical text, ruby and the glass effects render as they do in the mockups, and the mockup CSS carries straight over.
- **WinUI can't do it:** its text controls don't support vertical text or furigana.
- **Electron doesn't fit:** it ships its own 100 MB+ copy of Chromium and would need bindings to reach the Rust crates.

| Piece | Tech | Borrowed from |
|---|---|---|
| All screens | Svelte 5 + TS, with the glass and gel styles from `design/` | — |
| EPUB, 縦書き, furigana | Rust zip + XML parsing; WebView2 handles layout | Hoshi Reader Desktop's reader |
| Dictionary pop-up | The real Hachidori extension, loaded into WebView2 (`browser_extensions_enabled` + `extensions_path`), plus hachidori-relay embedded in the app | chidoripop |
| Anki | Hachidori's own button; manga cards also get the page image attached | chidoripop's `anki` crate |
| OCR: OneOCR | Native `oneocr.dll` from Snipping Tool (Windows only, so no port is needed) | chidoripop's `ocr-oneocr` crate |
| OCR: Screen AI | AuroraWright/screenai_ocr compiled in. It has the same C API as Google's library; the models come from the user's own Screen AI component. | chidoripop's `ocr-screenai` crate |
| PDF and manga | PDF.js; CBZ/ZIP; `.mokuro` files when they exist. Scanned pages get an invisible OCR text layer. | — |
| Matcha sync | KOReader sync (CrossPoint sync server) for reading position, plus CrossPoint's insights sync for stats | — |
| Library, notes, stats | SQLite in `%APPDATA%\Gromit Reader\` | — |
| Tidepool | The window title is set to "<book> — Gromit Reader", and every page read goes to `reading-log.sqlite` | — |
| Claude explanations | Runs the user's `claude -p … --output-format json`, so it uses their Claude Code login | — |
| Installer | Tauri NSIS `setup.exe` with the updater plugin | — |

## Decisions from the design review

- **Name:** Gromit Reader, with no kanji name.
- **Matcha devices** (Xteink X4, M5PaperMono) sync through a server; the app doesn't connect to them directly.
- **The pop-up should be Hachidori itself**, not a lookalike.
- **Reader:**
  - A proper full-screen mode, with settings and stats behind a button.
  - Per-book notes.
- **VN mode:**
  - One sentence at a time.
  - Background photo and music; the photo changes every N lines (default 10).
  - A Claude "explain this line / scene so far" card.
- **OCR:**
  - It happens automatically, with no engine picker and no GPU toggle.
  - It uses OneOCR natively and Screen AI through owocr's reimplementation.
- **Language:** each book's language is guessed automatically (from `dc:language`, falling back to whether its text contains kana); there's no UI language picker on the reader.
- **Highlights + Anki is still open.** The recommendation:
  - Make re-reading highlights in context the main way to review them, with a per-book notebook.
  - Add resurfacing as a Library card.
  - Drop the separate Anki preview, since Hachidori already mines.

## Built so far (not yet compiled)

- `src-tauri/src/epub.rs`:
  - Reads metadata, spine and cover.
  - Guesses language and vertical layout.
  - Computes KOReader's partial-MD5 book ID, which is used for sync.
  - Serves files from inside the book.
- `src-tauri/src/db.rs`:
  - `library.sqlite`: books and positions.
  - `reading-log.sqlite` (`pages_read`, one row per page with its text, character count and times), plus a `meta` table that describes it.
- `src-tauri/src/lib.rs`:
  - Commands for import, open, save position and log page.
  - A `book://` protocol that serves files from inside EPUBs.
  - The main window, created with browser extensions enabled.
  - A hidden window for Hachidori's engine host page.
  - A Hachidori settings window.
- `src-tauri/src/hachidori.rs`: finds the prepared extension and its ID.
- UI:
  - The Aero shell: sky, custom title bar and gel buttons.
  - Library: add books, drag and drop, cover grid.
  - Reader:
    - Paginates with CSS multi-column (vertical and horizontal).
    - Turns pages with the keyboard, the wheel or the page edges.
    - Full-screen mode (F11).
    - Font size controls.
    - Saves position and logs each page.

## Next

1. **`scripts/prepare-hachidori.mjs`:**
   - Download Hachidori's Chrome release.
   - Verify its SHA-256.
   - Give it a fixed key, saved in `src-tauri/hachidori-key.json`.
   - Copy in `src-tauri/hachidori-addon/gromit/`, our engine host page.
   - Write `src-tauri/hachidori.json`.
2. **The `gromit/host.html` + `host.js` engine host page.** WebView2 has no `chrome.offscreen`, so this page runs Hachidori's `offscreen.html` in a frame and links to your browser's Hachidori through the relay on 8771. chidoripop's `overlay/extension-addons/chidoripop/host.js` is the reference.
3. **First build and spike.** Confirm that Hachidori pop-ups appear on the reader page, including in vertical text. To test without clicking, run with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` and check through CDP.
4. **The rest of the screens**, in this order:
   1. Notes.
   2. Settings/stats drawer.
   3. VN mode.
   4. Manga/PDF + OCR.
   5. Matcha sync.
   6. Insights.
   7. Claude explanations.

## Open questions

- What format Tidepool expects to ingest. `reading-log.sqlite` is a first guess.
- How Matcha's insights sync works. It isn't in the README, so the format has to be read from the source.
- Which Highlights direction to build.
