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
| Dictionary pop-up | The real Hachidori extension, loaded into WebView2 in its overlay mode, with our engine host page. It's linked to the Hachidori in your browser through a relay: Gromit's own (`relay.rs`), or the Hachidori Relay add-on while Anki is open. | chidoripop (the idea only) |
| Anki | Hachidori's own button, which mines through the linked browser's Anki setup; manga cards also get the page image attached | — |
| OCR | [PP-OCRv6_manga](https://huggingface.co/Kellenok/PP-OCRv6_manga) v0.3 (DB detector + CTC recognizer, ONNX), run with ONNX Runtime (`ort`, linked statically) in `ppocr.rs`. Downloaded on first use. | chidoripop (the idea only) |
| Manga | CBZ/ZIP; `.mokuro` files beside a CBZ or mokuro's own folder output; the mokuro.moe catalog (`moe.rs`). | — |
| PDF | PDF.js 6, through byte ranges; its own text layer when there is one, OCR when not | — |
| Matcha sync | KOReader sync (CrossPoint sync server) for reading position, plus CrossPoint's insights sync for stats | — |
| Library, notes, stats | SQLite in `%APPDATA%\Gromit Reader\` | — |
| Tidepool | The window title is set to "<book> — Gromit Reader", and every page read goes to `reading-log.sqlite` | GSM's database, which Tidepool already reads |
| Claude explanations | Runs the user's `claude -p … --output-format json`, so it uses their Claude Code login | — |
| Installer | Tauri NSIS `setup.exe`: per-user, English and Japanese, `.epub`/`.cbz`/`.mokuro` associations | — |
| Updates | The updater plugin, reading `latest.json` from GitHub Releases; built and signed by `.github/workflows/release.yml` on a `v*` tag | — |

## Decisions

- **Name:** Gromit Reader, with no kanji name.
- **Matcha devices** (Xteink X4, M5PaperMono) sync through a server; the app doesn't connect to them directly.
- **The pop-up is Hachidori itself**, not a lookalike.
- **No chidoripop code.** Gromit takes chidoripop's ideas (OCR, and a Hachidori linked to the browser's) and builds them itself.
- **Reader:** a proper full-screen mode, with settings and stats behind a button; per-book notes.
- **VN mode:** one sentence at a time; background photo and music, the photo changing every N lines (default 10); a Claude "explain this line / scene so far" card.
- **OCR:** automatic, with no engine picker and no GPU toggle. PP-OCRv6_manga replaced OneOCR: it's built for manga, runs on every platform (so it can be tested off Windows), and reads text OneOCR and mokuro miss. Screen AI was dropped.
- **Language:** each book's language is guessed automatically (from `dc:language`, falling back to whether its text contains kana).
- **Highlights:** re-reading them in context is the main way to review them, with a per-book notebook and resurfacing on the Library. There's no separate Anki preview, since Hachidori already mines.
- **Private app:** Gromit is a personal reader. The mokuro.moe catalog is used as its own catalog page uses it.

## How Hachidori runs inside Gromit

- `npm run prepare:hachidori` (`scripts/prepare-hachidori.mjs`):
  - Downloads the pinned Chrome release (0.5.0) and checks its SHA-256 against the pin in the script.
  - Unpacks it into `src-tauri/extensions/hachidori/`. `--from <folder or zip>` uses a local build instead.
  - Adds the fixed public key from `src-tauri/hachidori-key.json` to the manifest. That gives extension ID `bcokjcgaanenchhkiaeccbenkjnmoaba`, so Hachidori's storage survives updates.
  - Turns on `OVERLAY_MODE`, Hachidori's contract for embedding apps (`docs/overlay-mode.md` in Hachidori).
  - Copies in our host page and writes `src-tauri/hachidori.json`.
- **The host page** (`src-tauri/hachidori-addon/gromit/host.js`) stays open in a hidden window.
  - **Engine:** with no `chrome.offscreen` (WebView2), it holds Hachidori's `offscreen.html` in a frame.
  - **Linking:** with `?link=1` it sends `hd_sharing_client_link`, which links to Hachidori in your browser through the relay on `127.0.0.1:8771`. If the relay isn't up, it retries every 15 s.
  - **Status:** it reports its state in `document.title`, which Rust reads and passes to the Hachidori chip. If nothing comes within 20 s, the chip offers Restart.
- **The relay** (`src-tauri/src/relay.rs`) is a port of the add-on's `server.py`: the browser's Hachidori connects to `/host`, Gromit's to `/link`, and text frames pass between them unread. It refuses web pages (only `chrome-extension://` and `hoshi://hoshidicts` origins) and stays on this computer.
  - It runs only while Anki doesn't. Once a second, it checks for `anki.exe`, `anki`, or Python running Anki; when Anki appears it closes and frees the port, which the add-on retries every 10 s. Both Hachidoris reconnect to whichever relay is there.
  - Settings → Hachidori can turn it off (`hachidori.relay`).
  - The add-on warns once if Anki starts in the second before Gromit steps aside.
- **Release builds** use `npm run release`, which prepares Hachidori and bundles it through `src-tauri/tauri.bundle.conf.json`.
- **Links:** Hachidori's link buttons arrive as `hachidori-open-external` events; the layout opens plain http(s) URLs in the system browser and refuses anything else.

## What's built

Every designed screen, in English and Japanese:

- **Library:** continue reading, today's minutes against the goal, resurfaced highlights, shelves, import by dialog or drag and drop, mark finished, remove. Books opened from Explorer, or on the command line, go to the running app from any screen.
- **Reader:** CSS multi-column pagination in both directions; places kept as character offsets; toolbar, running head, seek bar with time left; session card; notes, bookmarks and four-colour highlights with an editable note on each; select to highlight, note or explain; full screen with the settings & stats drawer; illustrations on pages of their own.
- **VN mode:** sentences one at a time with furigana and a backlog; backgrounds from the book's own pictures in story order, a photo folder, or the cover; music; auto-advance at your speed; Claude's line and scene cards; "attach scene to card".
- **Manga and PDF:** right-to-left reading, two-page spreads (cover and wide pages alone, a per-book shift; comics' page sizes come from the image headers, so wide pages are known before they load), full screen, thumbnails, the invisible text layer, read-ahead OCR, background OCR of scanned PDFs, "attach page to card".
- **Mokuro catalog** (`/mokuro`): mokuro.moe's series with covers, search, genre chips and four sorts; a series' volumes, added one at a time or all at once, with progress, under their Japanese titles.
- **Highlights:** all or by book, colour filter, recolour, delete, Markdown export.
- **Insights:** today, streak, week, best day, speed; the 26-week calendar; reading by book; devices; the last book finished.
- **Sync & settings:** Hachidori and its relay, Anki, OCR (with the model download), Claude, Matcha, VN mode, Tidepool.
- **Two looks** (Sync & settings › Look, the `ui.theme` setting):
  - **Teatime**, the default: a parlour backdrop (`Parlour.svelte`), a knitted title bar, custard panels with a stitched seam, plasticine buttons, books on wooden shelves, and knitted progress bars. Fonts: Fraunces and Nunito, bundled; Japanese UI text uses the system fonts.
  - **Aero**: the original sky and glass.
  - `teatime.css` restyles the shared classes. Each component keeps its own Teatime rules in a `:global(:root[data-theme="teatime"]) { … }` block at the end of its styles, so Aero is untouched.
  - Not themed yet: the manga reader's stage and VN mode, which keep the Aero look.

The backend (`src-tauri/src/`):

- `epub.rs`: metadata, spine, cover, table of contents (nav, then NCX), spine sizes, pictures in reading order, KOReader's partial-MD5 ID.
- `comic.rs`: CBZ pages in natural order, ComicInfo.xml, `.mokuro` text, and `.mokuro` folder volumes (pages read only from the volume's own folder).
- `ppocr.rs`: the OCR pipeline, as the model's own example does it: OpenCV-style bilinear resizing in BGR, DB post-processing with findContours-equivalent outline tracing and unclipping, CTC greedy decoding, character boxes from CTC frame positions, and manga reading order (bubbles right to left in bands down the page, columns right to left).
- `moe.rs`: the catalog API and volume downloads (the `.mokuro` checked against the manifest's SHA-256), one at a time. The catalog and series are kept on disk and shown at once, then refreshed by the page when stale (an hour, ten minutes); covers are kept 30 days and served through `book://` (`_moe/cover/…`), at most six downloading at once.
- `smart.rs`: Smart downloads' plan, from what's wanted and what's here: what to keep, fetch and clear within the room. `backend.rs` gathers the series you're reading (volumes opened, read by the log, or cleared) and the For you picks, carries the plan out on a thread of its own (20 s after start, soon after a change, every 15 min, each minute while downloading), and notes each volume in `smart_volumes` (fetched, cleared once finished, removed by you).
- `db.rs`: migrations by `PRAGMA user_version`; books, notes, settings, device positions and the OCR cache in `library.sqlite`; `pages_read` in `reading-log.sqlite`, counted as GSM and Tidepool count characters.
- `tz.rs`: local days by the offset each moment had, from the offsets the frontend measures (daylight saving included).
- `sync.rs`: KOReader progress and CrossPoint insights, batched as Matcha batches them.
- `relay.rs`, `claude.rs`, `anki.rs`, `hachidori.rs`, `backend.rs` (every command), `lib.rs` (Tauri), `devserver.rs` (the backend over HTTP, for testing).

### Security

- **Book content can't run script.** `chapter.ts` drops scripts, frames, forms, SVG animation, event handlers, styles and every URL-bearing attribute in any namespace, then puts back only the book-internal links it rewrote.
- **A Content-Security-Policy** (`tauri.conf.json`) allows scripts only from the app itself (plus Tauri's hashes and wasm for PDF.js), so a `javascript:` link or inline handler is blocked even if the sanitiser missed it.
- **The page names no paths to write:** Markdown export goes through `export_text`, which shows the save dialog itself. Cover saving checks the book ID and that the bytes are a PNG.
- **Downloads are checked:** the OCR model against pinned SHA-256s, mokuro.moe's `.mokuro` against its manifest.
- The dev server only answers scripts and pages on this computer.

### Testing on Linux

- **No Hachidori:** WebKitGTK can't load Chrome extensions, so `hachidori::locate` returns nothing off Windows.
- **Blank window in a sandbox:** WebKitGTK runs the page's JavaScript but paints nothing without GPU device nodes.
- **The harness:** `scripts/dev/reader-harness.mjs` runs `gromit-devserver` (the real backend over HTTP) on a throwaway data folder and drives the frontend in headless Chromium. It intercepts `http://book.localhost/` over CDP, answers Tauri's `invoke`, records event listeners (`page.emit`), and logs CSP violations.
- **The production build under the CSP:** `scripts/dev/serve-build.mjs` serves `build/` with the policy from `tauri.conf.json` and hashes for the inline scripts, as Tauri adds them.
- `scripts/dev/reader-preview.mjs` screenshots a book; `scripts/dev/demo-media.mjs` makes the README's media.
- **The OCR model on real pages:** `GROMIT_PPOCR_DIR=<model dir> GROMIT_OCR_PAGES=a.jpg,b.jpg cargo test --release reads_real_pages -- --ignored --nocapture`.
- **The relay against real Hachidoris:** Hachidori's own two-Chrome test (`test/chrome-sharing.mjs`) runs with Gromit's relay in place of the add-on's `server.py`:
  - `cargo build --features devserver --bin gromit-relay` in `src-tauri`, then `HACHIDORI_RELAY_SERVER=<gromit>/scripts/dev/hachidori-relay.py node test/chrome-sharing.mjs` in Hachidori.
  - On 2026-11-07 (Hachidori 0.5.0) 14 of 17 checks passed: linking, lookups and mining through the host, shared settings and personal dictionary, dictionary replacement, the host closing and coming back, unlinking, and a linked overlay like Gromit's.
  - The other three are by design: the add-on's Yomitan-compatible HTTP API (two checks), which Gromit's relay doesn't have, and sharing with other computers, which it refuses. The network check stops the test, so the later checks need it skipped in a copy of the test.

## What the other apps expect

### Tidepool (`tidepool` repo, v0.12)

- **No import format.** Tidepool reads GameSentenceMiner's `gsm.db` directly every 30 s, groups `game_lines` into runs and stores one `log_entries` row per run.
- **Gromit's log already fits that shape:** `pages_read` holds timestamped text with counts, and the character rule matches Tidepool's `gsm_chars`.
- **What's left is on Tidepool's side:** a reader module modelled on `apps/desktop/src-tauri/src/gsm.rs` that polls `reading-log.sqlite`, a new `source` value (a `CHECK` constraint change), and hiding overlapping `auto` entries.

### Matcha / CrossPoint sync (`matcha-reader` repo, client side only)

- **KOReader sync:** `GET /users/auth`, `GET /syncs/progress/<doc>`, `PUT /syncs/progress`, with `x-auth-user` and `x-auth-key` (MD5 of the password).
- **Book IDs:** the MD5 of the file name (Matcha's default), or KOReader's partial MD5 when Document Matching is Binary. Gromit offers both.
- **`progress`** is a KOReader xpointer, `/body/DocFragment[N]/body/…/text()[k].offset`, with N the spine index + 1 and the offset in code points; `percentage` is weighted by bytes.
- **Manga and PDFs** (`KOReaderSyncActivity`'s paged books): `progress` is the 1-based page as text, `percentage` is (page + 1) / pages.
  - A manga folder's ID is the MD5 of its name, whatever the matching; a `.mokuro` volume is the folder beside it, so "X.mokuro" is "X".
  - Twins (`KOReaderDocumentId::twinFilenameHashes`): when a comic's own ID has no position, Gromit tries "X" for "X.cbz", and "X.epub", "X.cbz", "X.pdf", "X.xtc", "X.xtch" for the folder "X". A twin's pages needn't line up, so only its percentage is used.
- **Insights,** as `src/stats/StatsSync.cpp` sends them:
  - `PUT /api/v1/documents` with a book's file name and language on its first upload.
  - `PUT /api/v1/stats/books`: 20 days per item, 5 items per request, one item even with no new day.
  - `PUT /api/v1/stats/global`: 20 days per request; `streak` is the all-time longest; `sessions` is 0 (counted per book only); time of day in Matcha's parts, 6–12, 12–18, 18–24, 0–6.
  - Days go from the last one sent (sent again, as its minutes grow), all of them the first time. Gromit keeps that marker in `sync.insightsSent` and clears it on sign-in.
  - Each upload is a per-device snapshot under Gromit's own `device_id`.
  - A plain KOReader sync server answers 404 to these; Gromit then sends no reading time and reports no error (Matcha sends none to its "KoSync" server type either).

## Still to check on Windows

1. **Hachidori in WebView2:** run `npm run prepare:hachidori`, then `npm run tauri dev`. Check that the extension loads, that the chip reaches *linked* with the browser's Hachidori sharing (through Gromit's relay, then again with Anki open), that pop-ups appear on vertical text, and that link buttons open in the browser. To drive it through CDP, run with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`: Tauri passes WebView2 arguments of its own, which makes WebView2 ignore that variable, so Gromit adds it to them (`browser_args` in `lib.rs`). `.github/workflows/windows-e2e.yml` does this on a GitHub Windows runner.
2. **Anki detection** with the newer Anki launcher (`pythonw.exe -m aqt`).
3. **The CSP in WebView2** with Hachidori's pop-up frames (`chrome-extension:` is allowed in `frame-src`, `img-src`, `font-src` and `style-src`).
4. **Claude Code** from an npm install (`claude.cmd`) under a profile path with spaces.
5. **The installer:** file associations, the language selector, per-user install.
6. **Sync** against a real CrossPoint server, with Matcha reading the same book.

## Next

- **Tidepool:** the Gromit reader module described above, in Tidepool.
- **A "mined" count** in the session card, which needs a signal from Hachidori.

## Releases

- A `v*` tag builds the installer on a Windows runner (Rust tests first), signs the updater files and makes a **draft** release with the installer, its `.sig` and `latest.json`. Run by hand, the workflow only builds and keeps the installer as an artifact.
- The signing key's public half is `plugins.updater.pubkey` in `tauri.conf.json`; the private key and its password are the repo secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (kept locally in `~/.tauri/gromit-reader.key*`, never in the repo).
- The updater fetches `https://github.com/bee-san/gromit-reader/releases/latest/download/latest.json`, which needs no sign-in only when the release is public: while the repo is private, update checks fail politely in Settings and the startup check stays quiet.
- To release: bump `version` in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, tag `vX.Y.Z`, push the tag, check the draft, publish.

## Open questions

- How the CrossPoint server merges insights from more than one device.
