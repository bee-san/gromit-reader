# Gromit Reader

A Japanese-first book reader for Windows, with a Frutiger Aero look. It has vertical text (縦書き), Hachidori pop-ups, a VN mode, manga and scanned-PDF OCR, Matcha-compatible stats and sync, and a reading log for Tidepool.

**Status: early work in progress.** The app is scaffolded and the first slice of code is written. It has not been built or run yet: the first build was stopped partway through.

## What's here

| Path | What it is |
|---|---|
| `design/` | The design canvas: one `.dc.html` artboard per screen plus `canvas.json` (layout and titles). They were made on claude.ai and use its Design canvas format, so they open there, not as plain web pages. |
| `docs/PLAN.md` | The tech stack, the decisions from the design review, what's built, and what's next. |
| `src-tauri/` | Rust core (Tauri 2): EPUB parsing, the library and reading-log databases, the `book://` file server, and Hachidori loading. |
| `src/` | The SvelteKit UI: the Aero shell, the library, and the reader with vertical pagination. |

## Running it (once it builds)

Prerequisites: Rust 1.88 or newer, Node 22 or newer, and the MSVC Build Tools.

```bash
npm install
npm run tauri dev
```

Data lives in `%APPDATA%\Gromit Reader\`:
- `library.sqlite`: your books and reading positions.
- `reading-log.sqlite`: one row per page read, which Tidepool can absorb.

## Licence

GPL-3.0-or-later. The app loads Hachidori and borrows approaches from chidoripop and Hoshi Reader Desktop, all of which are GPL-3.0.
