mod db;
mod epub;
mod hachidori;

use anyhow::anyhow;
use db::{Book, Db, NewBook, PageRead};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{http, AppHandle, Manager, State, Url, WebviewUrl, WebviewWindowBuilder};

/// Open EPUB archives, keyed by book ID, so the book:// protocol does not
/// reopen the zip for every image.
struct Archives(Mutex<HashMap<String, epub::Archive>>);

struct HachidoriState(hachidori::Hachidori);

const HOST_WINDOW: &str = "hachidori-host";
const SETTINGS_WINDOW: &str = "hachidori-settings";

fn message(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportOutcome {
    books: Vec<Book>,
    errors: Vec<String>,
}

fn import_one(db: &Db, path: &Path) -> anyhow::Result<Book> {
    let id = epub::partial_md5(path)?;
    let info = epub::parse(path)?;
    db.upsert_book(&NewBook {
        id,
        path: path.to_string_lossy().into_owned(),
        title: info.title,
        author: info.author,
        language: info.language,
        vertical: info.vertical,
        cover: info.cover,
        spine_len: info.spine.len() as i64,
    })
}

#[tauri::command]
async fn import_books(db: State<'_, Db>, paths: Vec<String>) -> Result<ImportOutcome, String> {
    let mut books = Vec::new();
    let mut errors = Vec::new();
    for p in paths {
        let path = PathBuf::from(&p);
        match import_one(&db, &path) {
            Ok(book) => books.push(book),
            Err(e) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or(p);
                errors.push(format!("{name}: {e:#}"));
            }
        }
    }
    Ok(ImportOutcome { books, errors })
}

#[tauri::command]
fn list_books(db: State<'_, Db>) -> Result<Vec<Book>, String> {
    db.books().map_err(message)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenedBook {
    book: Book,
    spine: Vec<String>,
}

#[tauri::command]
async fn open_book(db: State<'_, Db>, id: String) -> Result<OpenedBook, String> {
    let book = db
        .book(&id)
        .map_err(message)?
        .ok_or("That book is no longer in the library.")?;
    let info = epub::parse(Path::new(&book.path)).map_err(message)?;
    db.touch(&id).map_err(message)?;
    Ok(OpenedBook {
        book,
        spine: info.spine,
    })
}

#[tauri::command]
fn save_position(
    db: State<'_, Db>,
    id: String,
    chapter: i64,
    chapter_progress: f64,
    progress: f64,
) -> Result<(), String> {
    db.save_position(&id, chapter, chapter_progress, progress)
        .map_err(message)
}

#[tauri::command]
fn log_page(db: State<'_, Db>, page: PageRead) -> Result<(), String> {
    db.log_page(&page).map_err(message)
}

#[tauri::command]
fn reading_log_path(db: State<'_, Db>) -> String {
    db.log_path.to_string_lossy().into_owned()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HachidoriInfo {
    prepared: bool,
    id: Option<String>,
    version: Option<String>,
}

#[tauri::command]
fn hachidori_info(state: State<'_, HachidoriState>) -> HachidoriInfo {
    let p = state.0.prepared.as_ref();
    HachidoriInfo {
        prepared: p.is_some(),
        id: p.map(|p| p.id.clone()),
        version: p.map(|p| p.version.clone()),
    }
}

/// Opens (or reloads) the hidden window that keeps Hachidori's engine running.
/// The reader calls this once the main page has loaded, by which time WebView2
/// has finished loading the extension.
#[tauri::command]
fn hachidori_start(app: AppHandle, state: State<'_, HachidoriState>) -> Result<bool, String> {
    let Some(prepared) = &state.0.prepared else {
        return Ok(false);
    };
    let url = hachidori::page_url(prepared, "gromit/host.html")
        .parse::<Url>()
        .map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window(HOST_WINDOW) {
        window.navigate(url).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    WebviewWindowBuilder::new(&app, HOST_WINDOW, WebviewUrl::External(url))
        .title("Hachidori engine")
        .visible(false)
        .browser_extensions_enabled(true)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(true)
}

/// Hachidori's own settings page, in a normal window.
#[tauri::command]
fn open_hachidori_settings(app: AppHandle, state: State<'_, HachidoriState>) -> Result<(), String> {
    let Some(prepared) = &state.0.prepared else {
        return Err("Hachidori is not set up yet. Run `npm run prepare:hachidori` first.".into());
    };
    if let Some(window) = app.get_webview_window(SETTINGS_WINDOW) {
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    let url = hachidori::page_url(prepared, "settings.html")
        .parse::<Url>()
        .map_err(|e| e.to_string())?;
    WebviewWindowBuilder::new(&app, SETTINGS_WINDOW, WebviewUrl::External(url))
        .title("Hachidori settings — Gromit Reader")
        .inner_size(1100.0, 820.0)
        .browser_extensions_enabled(true)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Serves files from inside a book: http://book.localhost/<book id>/<path in the EPUB>.
fn serve_book(app: &AppHandle, request: &http::Request<Vec<u8>>) -> anyhow::Result<(Vec<u8>, &'static str)> {
    let path = percent_encoding::percent_decode_str(request.uri().path())
        .decode_utf8()?
        .into_owned();
    let (id, inner) = path
        .trim_start_matches('/')
        .split_once('/')
        .ok_or_else(|| anyhow!("not a book URL"))?;
    let archives = app.state::<Archives>();
    let mut open = archives.0.lock().map_err(|_| anyhow!("book cache unavailable"))?;
    if !open.contains_key(id) {
        let book = app
            .state::<Db>()
            .book(id)?
            .ok_or_else(|| anyhow!("unknown book"))?;
        open.insert(id.to_string(), epub::open(Path::new(&book.path))?);
    }
    let archive = open.get_mut(id).expect("inserted above");
    let bytes = epub::read_bytes(archive, inner)?;
    Ok((bytes, epub::mime_for(inner)))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol("book", |ctx, request| {
            let response = http::Response::builder().header("Access-Control-Allow-Origin", "*");
            let built = match serve_book(ctx.app_handle(), &request) {
                Ok((bytes, mime)) => response
                    .header(http::header::CONTENT_TYPE, mime)
                    .body(bytes),
                Err(e) => response
                    .status(http::StatusCode::NOT_FOUND)
                    .header(http::header::CONTENT_TYPE, "text/plain; charset=utf-8")
                    .body(format!("{e:#}").into_bytes()),
            };
            built.expect("valid response")
        })
        .setup(|app| {
            let data_dir = app.path().data_dir()?.join("Gromit Reader");
            app.manage(Db::open(&data_dir)?);
            app.manage(Archives(Mutex::new(HashMap::new())));

            let hachidori = hachidori::locate(app.handle());
            let mut main = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Gromit Reader")
                .inner_size(1280.0, 860.0)
                .min_inner_size(960.0, 640.0)
                .decorations(false)
                .browser_extensions_enabled(true);
            if let Some(dir) = &hachidori.extensions_dir {
                main = main.extensions_path(dir);
            }
            main.build()?;
            app.manage(HachidoriState(hachidori));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            import_books,
            list_books,
            open_book,
            save_position,
            log_page,
            reading_log_path,
            hachidori_info,
            hachidori_start,
            open_hachidori_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running Gromit Reader");
}
