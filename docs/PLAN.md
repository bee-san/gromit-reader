# Gromit Reader: plan

## Stack

The app is built on **Tauri 2**: a Rust core with a Svelte 5 + TypeScript UI running in WebView2, and SQLite for storage.

- **It's the same stack the related projects use.** Hoshi Reader Desktop is Tauri + Svelte, and GameSentenceMiner's overlay already embeds Hachidori the way we do.
- **WebView2 is Chromium, so the hard rendering is already done.** Vertical text, ruby and the glass effects render as they do in the mockups, and the mockup CSS carries straight over.
- **WinUI can't do it:** its text controls don't support vertical text or furigana.
- **Electron doesn't fit:** it ships its own 100 MB+ copy of Chromium and would need bindings to reach the Rust code.

| Piece | Tech | Idea from |
|---|---|---|
| All screens | Svelte 5 + TS, with the glass and gel styles from `design/` | — |
| EPUB, 縦書き, furigana | Rust zip + XML parsing; WebView2 handles layout | Hoshi Reader Desktop's reader |
| Dictionary pop-up | The real Hachidori extension, loaded into WebView2 in its overlay mode, with our engine host page. It is linked to the Hachidori in your browser through Hachidori Relay (in Anki), so it uses the dictionaries you already have. | chidoripop (the idea only) |
| Anki | Hachidori's own button, which mines through the linked browser's Anki setup; manga cards also get the page image attached | — |
| OCR: OneOCR | Native `oneocr.dll` from Snipping Tool (Windows only, so no port is needed), called from our own Rust | chidoripop (the idea only) |
| OCR: Screen AI | AuroraWright/screenai_ocr compiled in. It has the same C API as Google's library; the models come from the user's own Screen AI component. | chidoripop (the idea only) |
| PDF and manga | PDF.js; CBZ/ZIP; `.mokuro` files when they exist. Scanned pages get an invisible OCR text layer. | — |
| Matcha sync | KOReader sync (CrossPoint sync server) for reading position, plus CrossPoint's insights sync for stats | — |
| Library, notes, stats | SQLite in `%APPDATA%\Gromit Reader\` | — |
| Tidepool | The window title is set to "<book> — Gromit Reader", and every page read goes to `reading-log.sqlite` | GSM's database, which Tidepool already reads |
| Claude explanations | Runs the user's `claude -p … --output-format json`, so it uses their Claude Code login | — |
| Installer | Tauri NSIS `setup.exe` with the updater plugin | — |

## Decisions from the design review

- **Name:** Gromit Reader, with no kanji name.
- **Matcha devices** (Xteink X4, M5PaperMono) sync through a server; the app doesn't connect to them directly.
- **The pop-up should be Hachidori itself**, not a lookalike.
- **No chidoripop code.** Gromit takes chidoripop's ideas (OCR, and a Hachidori linked to the browser's) and builds them itself.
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

## How Hachidori runs inside Gromit

- `npm run prepare:hachidori` (`scripts/prepare-hachidori.mjs`):
  - Downloads the pinned Chrome release (0.5.0) and checks its SHA-256 against the pin in the script.
  - Unpacks it into `src-tauri/extensions/hachidori/`. `--from <folder or zip>` uses a local build instead.
  - Adds the fixed public key from `src-tauri/hachidori-key.json` to the manifest. That gives extension ID `bcokjcgaanenchhkiaeccbenkjnmoaba`, so Hachidori's storage survives updates. The private half isn't needed and isn't kept.
  - Turns on `OVERLAY_MODE`, Hachidori's contract for embedding apps (`docs/overlay-mode.md` in Hachidori): no first-run tab, no auto-hosting, timers instead of `chrome.alarms`, and outside links handed to the app.
  - Copies in our host page and writes `src-tauri/hachidori.json`.
- **The host page** (`src-tauri/hachidori-addon/gromit/host.js`) stays open in a hidden window.
  - **Engine:** with no `chrome.offscreen` (WebView2), it holds Hachidori's `offscreen.html` in a frame. Hachidori's background expects the host to keep that page alive, and trusts it because the frame's `sender.url` is `offscreen.html`.
  - **Linking:** with `?link=1` it sends `hd_sharing_client_link`, which links to Hachidori in your browser through the relay on `127.0.0.1:8771`. If the relay isn't up, it retries every 15 s.
  - **Status:** it reports its state in `document.title`. Rust reads that with `on_document_title_changed` and passes it to the Library's Hachidori chip.
  - **Timeout:** if the page reports nothing within 20 s, the chip shows an error and offers Restart.
  - **Quitting:** closing the main window quits the app, so the hidden window doesn't keep it running.
- **Release builds** use `npm run release`, which prepares Hachidori and bundles it through `src-tauri/tauri.bundle.conf.json`. Dev builds don't need it.
- **Links:** Hachidori's link buttons arrive as `hachidori-open-external` events. The layout opens them in the system browser and refuses anything that isn't a plain http(s) URL.
- **Checked in Chromium, not yet in WebView2:**
  - Chromium derives the same extension ID from the key.
  - With `chrome.offscreen` hidden in the worker and the page, an `hd_status` request goes through the background to the framed engine, and the engine answers.
  - With no relay running, the page reports `link-failed` with Hachidori's own message.
- **Overlay mode's default is hover look-ups.** You can change the activation key in Hachidori's settings.

## Built so far

- `src-tauri/src/epub.rs`:
  - Reads metadata, spine, cover and the table of contents (EPUB 3 nav, falling back to the EPUB 2 NCX).
  - Records each spine item's size, so progress can be weighted by bytes as Matcha does.
  - Guesses language and vertical layout.
  - Computes KOReader's partial-MD5 book ID.
  - Serves files from inside the book.
- `src-tauri/src/db.rs`: migrations counted by `PRAGMA user_version`.
  - `library.sqlite`:
    - `books`, with positions stored as character offsets.
    - `notes` (notes and bookmarks).
    - `settings`, as JSON values.
  - `reading-log.sqlite`: `pages_read`. Characters are counted as GSM and Tidepool count them, without punctuation, symbols or spaces.
  - Reading speed comes from the log.
- `src-tauri/src/lib.rs`:
  - Commands for import, open, positions, layout, notes, settings and the reading log.
  - The `book://` protocol.
  - Launch files: `gromit-reader book.epub` adds the book and opens it.
  - `GROMIT_DATA_DIR`, to point the app at another data folder.
  - The Hachidori host and settings windows.
- UI:
  - The Aero shell.
  - Library: add books, drag and drop, cover grid, and the Hachidori chip with its link switch.
  - Reader:
    - **Pagination:** CSS multi-column, vertical and horizontal.
    - **Positions:** kept as character offsets (`src/lib/textindex.ts` and `src/lib/reader/paginator.ts`), so changing font size, window size, layout or furigana keeps your place. A page with no text, such as an illustration, is remembered as "the page before character N".
    - **Toolbar,** as designed:
      - 縦書き/横書き.
      - Furigana.
      - Text size.
      - Bookmark.
      - Notes.
      - Full screen.
      - A contents menu under the chapter name.
    - **Running head and folio.**
    - **Seek bar,** with time left at your pace.
    - **Session card:**
      - Active time, which pauses after 5 idle minutes.
      - Characters.
      - Speed.
      - Hachidori pop-ups.
    - **Notes panel:** notes and bookmarks, each jumping back to its page.
    - **Full screen:**
      - Floating buttons.
      - The settings & stats drawer, which also has the contents.
      - A progress line.
    - **Illustrations:** big ones get a centred page of their own.

### Testing on Linux

- **No Hachidori:** WebKitGTK can't load Chrome extensions, so `hachidori::locate` returns nothing off Windows.
- **Blank window in a sandbox:** in a sandboxed shell with no GPU device nodes, WebKitGTK runs the page's JavaScript but paints nothing.
- **Seeing the reader without Windows:** run `npm run dev`, then `node scripts/dev/reader-preview.mjs book.epub --out shots/`.
  - It drives the real frontend in headless Chromium, which uses Blink, as WebView2 does.
  - `invoke` is answered in the page from a small in-memory store.
  - Book data comes from the real parser.
  - Book files are served out of the EPUB by intercepting `http://book.localhost/` over CDP.
  - `scripts/dev/reader-harness.mjs` exports `launch()` for your own scenarios: keys, clicks, evaluate and screenshots.
- **Dumping a book:** `GROMIT_TEST_EPUB=book.epub cargo test parses_a_real_book -- --ignored --nocapture` prints a book's parse, including the `BOOK_JSON` the harness uses.

## What the other apps expect

### Tidepool (`tidepool` repo, v0.12)

- **No import format.** Tidepool has no generic import, watched folder or endpoint.
- **How it takes in reading:** it reads GameSentenceMiner's `gsm.db` directly, every 30 s.
  - It groups GSM's `game_lines` into runs.
  - It stores one `log_entries` row per run, with `detail {from, chars, lines, mined}`.
  - Those runs hide any overlapping window-title (`auto`) entries.
- **Gromit's log already fits that shape:** `pages_read` holds timestamped text with counts, and the character rule now matches Tidepool's `gsm_chars`.
- **What's left is on Tidepool's side.** It needs a reader module modelled on `apps/desktop/src-tauri/src/gsm.rs` that polls `reading-log.sqlite` and groups pages into sessions. It also needs a new `source` value, which means changing the `CHECK` constraint, and the same hiding of overlapping `auto` entries.
- **Window titles:** today Tidepool would only see "<book> — Gromit Reader" through a window rule. It logs the title whole, and only suggests it if the title has kana.

### Matcha / CrossPoint sync (`matcha-reader` repo, client side only)

- **Server:** `https://sync.crosspointreader.com` by default.
- **KOReader sync calls:**
  - `GET /users/auth`
  - `GET /syncs/progress/<doc>`
  - `PUT /syncs/progress`
- **Headers:**
  - `x-auth-user`.
  - `x-auth-key`, the MD5 of the password.
  - `Accept: application/vnd.koreader.v1+json`.
- **Book IDs:** Matcha's default is the MD5 of the file name, including `.epub`. It only uses KOReader's partial MD5 when Document Matching is set to Binary, so Gromit has to offer both.
- **`progress`** is a KOReader xpointer such as `/body/DocFragment[N]/body/div[2]/p[4]/text()[1].17`.
  - N is the spine index + 1.
  - The offset counts code points.
  - Matcha falls back to `DocFragment[N]` and `percentage` alone.
- **`percentage`** is weighted by bytes, which is what Gromit's progress already does.
- **Insights sync** (only for the CrossPoint server type):
  - `PUT /api/v1/documents`
  - `PUT /api/v1/stats/books`, which sends seconds per book per day, sessions and dates.
  - `PUT /api/v1/stats/global`.
  - Each is a per-device snapshot, so Gromit needs its own `device_id` rather than the device's fixed `crosspoint-reader`.
  - The server's source isn't public, so how it merges devices is unverified.

## Next

1. **Windows spike.** The Hachidori side can only be checked there.
   1. Run `npm run prepare:hachidori`, then `npm run tauri dev`.
   2. Confirm the extension loads.
   3. Confirm the Library chip reaches *linked*, with Anki and the browser's Hachidori open.
   4. Confirm pop-ups appear on vertical text.
   5. Confirm link buttons open in the browser.
   - To test through CDP, run with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`.
2. **Tidepool:** add the Gromit reader module described above, in Tidepool.
3. **The rest of the screens**, in this order:
   1. VN mode.
   2. Manga/PDF + OCR.
   3. Matcha sync:
      - xpointers from `TextIndex` positions; `chapter.ts` cleaning has to keep element indices mappable to the original XHTML.
      - Both book IDs.
      - Our own `device_id`.
   4. Insights.
   5. Claude explanations.
   6. Highlights.
4. **Smaller gaps:**
   - A single-instance plugin, so opening a second EPUB goes to the running app.
   - The `.epub` file association in the NSIS installer.
   - A "mined" count in the session card, which needs a signal from Hachidori.
   - Editing a note's text (`update_note` exists, but there's no UI for it yet).

## Open questions

- Which Highlights direction to build.
- How the CrossPoint server merges insights from more than one device.
