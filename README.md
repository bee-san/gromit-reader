# Gromit Reader

A Japanese-first book reader for Windows, with a Frutiger Aero look. It has vertical text (縦書き), Hachidori pop-ups, a VN mode, manga and scanned-PDF OCR, Matcha-compatible stats and sync, and a reading log for Tidepool.

![Reading 吾輩は猫である in vertical text](docs/media/reader-vertical.png)

| Turning pages | Your place survives every layout change |
|---|---|
| ![Turning pages in vertical text](docs/media/page-turns.gif) | ![The same sentence stays on screen through bigger text, horizontal text and furigana off](docs/media/keep-your-place.gif) |

| Library | Notes and bookmarks |
|---|---|
| ![The library, with covers and progress](docs/media/library.png) | ![The notes panel beside the page](docs/media/notes.png) |
| **Full screen, with settings & stats** | **Horizontal text (横書き)** |
| ![Full screen with the settings and stats drawer](docs/media/fullscreen-drawer.png) | ![The same book in horizontal text](docs/media/reader-horizontal.png) |

Screenshots are of public-domain books from [Aozora Bunko](https://www.aozora.gr.jp/). `node scripts/dev/demo-media.mjs` regenerates them. Hachidori's pop-up only appears in the Windows app, so it isn't in these.

**Status: early work in progress.** The library and the EPUB reader work: vertical and horizontal pages, furigana, notes, bookmarks, a contents menu, full screen with a settings & stats drawer, and a per-page reading log. Hachidori's engine host page and setup script are written and were checked in Chromium, but they haven't been tried in WebView2 on Windows yet. VN mode, manga/OCR, Matcha sync and Insights are still to come. See `docs/PLAN.md`.

## What's here

| Path | What it is |
|---|---|
| `design/` | The design canvas: one `.dc.html` artboard per screen plus `canvas.json` (layout and titles). They were made on claude.ai and use its Design canvas format, so they open there, not as plain web pages. |
| `docs/PLAN.md` | The tech stack, the decisions from the design review, how Hachidori runs inside the app, what Tidepool and Matcha expect, and what's next. |
| `src-tauri/` | Rust core (Tauri 2): EPUB parsing, the library and reading-log databases, the `book://` file server, and Hachidori loading. |
| `src-tauri/hachidori-addon/` | Our page that runs Hachidori's dictionary engine and links it to your browser's Hachidori. |
| `scripts/prepare-hachidori.mjs` | Downloads and checks the pinned Hachidori release and turns it into Gromit's copy. |
| `src/` | The SvelteKit UI: the Aero shell, the library, and the reader. |

## Running it

Prerequisites: Rust 1.88 or newer, Node 22 or newer, and on Windows the MSVC Build Tools.

```bash
npm install
npm run prepare:hachidori   # Windows: puts Hachidori into the app
npm run tauri dev
```

`npm run release` builds the Windows installer with Hachidori bundled.

**Dictionary pop-ups** use the Hachidori in your browser, through Anki:

- Keep Anki open with the Hachidori Relay add-on. Hachidori's Settings → Sharing offers to download the add-on.
- Gromit Reader links to your browser's Hachidori by itself.
- The Hachidori chip in the Library shows whether the link is up, and lets you turn it off.

<img src="docs/media/hachidori-link.png" alt="The Hachidori chip in the Library, linked to the browser's Hachidori" width="640">

Hachidori needs WebView2, so on Linux and macOS the reader works without pop-ups.

To open a book straight away, pass it on the command line: `gromit-reader book.epub`.

**Data lives in `%APPDATA%\Gromit Reader\`.** Set `GROMIT_DATA_DIR` to use another folder.
- `library.sqlite`: your books, where you are in each, notes, bookmarks and settings.
- `reading-log.sqlite`: one row per page read, which Tidepool can absorb.

## Licence

GPL-3.0-or-later. The app loads Hachidori and borrows ideas from chidoripop and Hoshi Reader Desktop, all of which are GPL-3.0.
