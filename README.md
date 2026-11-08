# Gromit Reader

A Japanese-first book reader for Windows, with two looks: Teatime, a cosy British parlour of wallpaper, knitting and clay buttons, and Frutiger Aero (switch under Sync & settings › Look). It has vertical text (縦書き), Hachidori pop-ups, a VN mode, manga with mokuro text or OCR (and the mokuro.moe catalog), Matcha-compatible stats and sync, Claude explanations, and a reading log for Tidepool.

![Reading 吾輩は猫である in vertical text](docs/media/reader-vertical.png)

| Turning pages | Your place survives every layout change |
|---|---|
| ![Turning pages in vertical text](docs/media/page-turns.gif) | ![The same sentence stays on screen through bigger text, horizontal text and furigana off](docs/media/keep-your-place.gif) |

| Library | VN mode |
|---|---|
| ![The library: continue reading, today's minutes, shelves](docs/media/library.png) | ![VN mode: one sentence at a time, with a backlog](docs/media/vn-mode.png) |
| **Insights** | **Highlights** |
| ![Insights: today, streak, this week, reading board, calendar](docs/media/insights.png) | ![Highlights in four colours, by book](docs/media/highlights.png) |
| **Select text to highlight, note or explain** | **Notes and bookmarks** |
| ![The selection bar: colours, note, explain](docs/media/highlighting.png) | ![The notes panel beside the page](docs/media/notes.png) |
| **Full screen, with settings & stats** | **Sync & settings** |
| ![Full screen with the settings and stats drawer](docs/media/fullscreen-drawer.png) | ![Settings: Hachidori, Anki, OCR, Claude, Matcha, VN mode, Tidepool](docs/media/settings.png) |
| **Horizontal text (横書き)** | **日本語 interface** |
| ![The same book in horizontal text](docs/media/reader-horizontal.png) | ![The library in Japanese](docs/media/library-ja.png) |

Screenshots are of public-domain books from [Aozora Bunko](https://www.aozora.gr.jp/). Insights shows a sample reading history. Hachidori's pop-up only appears in the Windows app, so it isn't in these. `node scripts/dev/demo-media.mjs` regenerates them.

## What it does

- **Reading.**
  - EPUBs in vertical or horizontal text, with ruby, a contents menu and full screen.
  - **Exact places:** your place is kept by character, so changing font size, window size, layout or furigana never loses it.
  - **Notes, bookmarks and highlights** in four colours. Select text and pick a colour; add or edit a note on any of them.
- **Hachidori pop-ups.**
  - The real Hachidori extension, inside the app.
  - It's linked to the Hachidori in your browser, so it uses the dictionaries and Anki setup you already have.
  - The link runs through Gromit's own relay, so Anki needn't be open. While Anki is open, its Hachidori Relay add-on takes over.
- **VN mode.**
  - One sentence at a time, with furigana and a backlog.
  - Backgrounds are the book's own illustrations, following the story with no spoilers, or your photos. Music comes from a folder.
  - Auto-advance at your reading speed.
- **Manga and PDFs.**
  - **Mokuro'd manga:** a CBZ with its `.mokuro` beside it, or mokuro's own output (a `.mokuro` file and its folder of pages).
  - **Two-page spreads**, as a printed volume lies open: right to left, the cover and wide (already two-page) scans on their own, with a button to shift the pairs by a page for volumes whose scans don't line up. One page at a time is a click away, and F11 reads full screen.
  - **Zoom** with Ctrl and the scroll wheel (or a touchpad pinch), `+` and `−`, or a double-click on the art, and `0` fits the page again. Drag the page (bubbles too) or scroll to look around it; scrolling on past its top or bottom turns the page. Zoom stays as you read: the next page opens where its reading starts, at the top right, and stepping back opens the previous one at its end. Hover pop-ups work at any zoom; drag-to-select look-ups work at 100%.
  - **The [mokuro.moe](https://mokuro.moe/catalog/) catalog:** browse over a thousand series by popularity (AniList members), rating, genre or how easy they are for you, and add volumes to the library in one click. The catalog, each series and the covers are kept on disk, so it opens at once and refreshes behind the grid.
  - **Difficulty and what you know:** each series' [jiten.moe](https://jiten.moe) difficulty and, with your jiten API key, the share of its words you know and about how many new words a page. Editions of one work are grouped.
  - **For you:** three picks at the top of the catalog, from your taste (Tidepool's log of what you read and watch, your jiten list, what you read in Gromit) and the right difficulty for you, plus one outside your usual stories. They learn from what you open, add, read and dismiss.
  - **Smart downloads,** as Netflix has them: give Gromit some room (Sync & settings → Smart downloads, 1 to 200 GB) and it keeps manga downloaded before you need it.
    - The next volumes of each series you're reading, most recently read first: one ahead while you're trying a series, five once you're into it. Then the first volume of your For you picks.
    - When the room is full, volumes it fetched that you've finished go first, a day after you last opened them. Volumes you added yourself use none of the room and are never touched.
    - A volume with your notes or highlights becomes yours. One you remove isn't fetched again, and a pick you dismiss goes.
    - In the library they're marked *Up next* or *For you*, and unopened picks wait on their own For you shelf. Volumes you add from the catalog download before them.
  - **Your Anki words go to jiten** each week (reviewed cards only, as jiten's own Anki import sends them), so what you know stays current. Settings → jiten.moe chooses the cards.
  - **OCR for everything else:** [PP-OCRv6_manga](https://huggingface.co/Kellenok/PP-OCRv6_manga), a 23 MB detector and recognizer fine-tuned on manga. It runs on your PC, about a page every 0.1 s, and is downloaded from Hugging Face the first time a page needs it.
  - Scanned PDFs are read in the background.
  - The text is an invisible layer, so Hachidori works on the page. "Attach page to card" adds the page to your last Anki card.
  - **Cards you mine get the pages:** add a card with Hachidori while reading, and a picture of the pages on screen goes in its picture field, as [GameSentenceMiner](https://github.com/bpwhelan/GameSentenceMiner) does for games. Gromit checks AnkiConnect for new cards every couple of seconds; with the [Anki Beacon](https://github.com/bpwhelan/AnkiBeacon) add-on posting to `http://127.0.0.1:8772/anki/events`, it hears at once.
  - Music from the same folder as VN mode, from a button in the toolbar.
- **Claude explanations.**
  - Explain a line's grammar, or the scene so far.
  - **Previously on…:** open a book after a week or more away (you choose how long) and it starts with a short recap of where you left off, in the reader, VN mode and Manga mode. It's made from the text before your place (reaching back a few chapters if this one has just begun), or a manga's speech bubbles from the pages before. Reading on Matcha in the meantime counts as not being away.
  - They run through the Claude Code install on your PC, and only ever see what you've already read.
- **Insights.**
  - Today's minutes against a goal, streaks, the week, best day and reading speed.
  - A 26-week calendar, per-book times, and the last book you finished.
- **What to read next.**
  - Japanese novels like the ones you've read lately, from [jiten.moe](https://jiten.moe), near the difficulty you read comfortably. That's judged by how fast you got through each book.
  - Each says which of your books it's like, how it compares in difficulty, and about how long it would take at your pace. A click opens its jiten.moe page, with a description and where to buy it.
  - Only your Japanese books' titles go to jiten.moe. Hide a suggestion, stop one of your books counting (its ⋯ menu), or turn suggestions off under Sync & settings.
- **Matcha sync.**
  - Reading positions through KOReader sync on a CrossPoint server. Positions travel as real xpointers, so Matcha lands on the same sentence.
  - Manga and PDF pages too, as the page number. A volume read as a folder on Matcha and as a `.cbz` here still finds its place.
  - Nothing needs changing on the Matcha side: Gromit speaks what its firmware already sends.
  - Reading time through CrossPoint's insights. A plain KOReader sync server (`koreader/kosync`) keeps positions only, and that's not an error.
- **Tidepool.**
  - Every page read goes into `reading-log.sqlite`, counted the way GameSentenceMiner and Tidepool count characters.
  - The window title names the book.
- **English and 日本語** interfaces.

## Status

Everything above is built.

- **Checked on Linux:** each screen, against the real backend in headless Chromium (the engine WebView2 uses), under the app's Content-Security-Policy. That includes OCR with the real model and adding volumes from mokuro.moe.
- **Untested,** because it needs Windows: the Hachidori extension inside WebView2, the installer, and sync against a real CrossPoint server. `docs/PLAN.md` lists exactly what still needs a Windows check.

## Running it

Prerequisites: Rust 1.88 or newer, Node 22 or newer, and on Windows the MSVC Build Tools.

```bash
npm install
npm run prepare:hachidori   # Windows: puts Hachidori into the app
npm run tauri dev
```

`npm run release` builds the Windows installer, with Hachidori bundled and `.epub`, `.cbz` and `.mokuro` files opening in Gromit Reader.

**Releases:** pushing a tag such as `v0.2.0` builds the installer in GitHub Actions (`.github/workflows/release.yml`) and makes a draft release. Publishing the release offers it to every copy of Gromit: Settings → About & updates checks GitHub Releases, and the app does too a few seconds after starting. Updates are signed; the workflow needs the `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets, and the app can only reach releases that are public.

**Dictionary pop-ups** use the Hachidori in your browser:

- Gromit runs the relay your browser's Hachidori shares itself through (on `127.0.0.1:8771`), and links to it by itself. Sharing is on in Hachidori from install.
- When Anki is open, Gromit steps aside for Anki's Hachidori Relay add-on, which can also share with your other computers.
- Settings → Hachidori shows whether the link is up.

On Linux and macOS everything works except the pop-ups, as WebKitGTK and WKWebView can't load Hachidori.

To open a book straight away, pass it on the command line: `gromit-reader book.epub`. A second launch sends its book to the window already open.

**Data lives in `%APPDATA%\Gromit Reader\`.** Set `GROMIT_DATA_DIR` to use another folder.
- `library.sqlite`: your books, places, notes, highlights, settings and the OCR cache.
- `reading-log.sqlite`: one row per page read, which Tidepool can absorb.
- `ppocr-manga\v0.3\`: the OCR model, downloaded from Hugging Face and checked against pinned SHA-256s.
- `mokuro.moe\`: volumes added from the catalog (by you or by Smart downloads), each a `.cbz` with its `.mokuro`.
- `cache\mokuro.moe\`: the catalog, series and covers as last fetched (safe to delete).
- `cache\jiten\` and `cache\anilist\`: jiten.moe's manga decks, AniList's members and recommendations, your taste anchors, and when your Anki words last went to jiten (safe to delete).

### Working on the UI without Windows

```bash
npm run dev                                                   # the Vite dev server on :1420
node scripts/dev/reader-preview.mjs book.epub --out shots/    # screenshots of the reader
```

`scripts/dev/reader-harness.mjs` starts `gromit-devserver`, the real backend over HTTP (`cargo run --features devserver --bin gromit-devserver`), on a throwaway data folder. It then drives the frontend in headless Chromium, so you can script keys, clicks and screenshots. `scripts/dev/serve-build.mjs` serves `npm run build` with the app's CSP, to check nothing it needs is blocked.

## Licence

GPL-3.0-or-later. The app loads Hachidori and borrows ideas from chidoripop and Hoshi Reader Desktop, all of which are GPL-3.0. The OCR model, [PP-OCRv6_manga](https://huggingface.co/Kellenok/PP-OCRv6_manga), is Apache-2.0 and is downloaded, not bundled.
