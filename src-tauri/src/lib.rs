mod db;
mod epub;
mod hachidori;

use anyhow::anyhow;
use db::{Book, Db, NewBook, NewNote, Note, PageRead, Position};
use hachidori::HostStatus;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{http, AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Open EPUB archives, keyed by book ID, so the book:// protocol does not
/// reopen the zip for every image.
struct Archives(Mutex<HashMap<String, epub::Archive>>);

struct HachidoriState {
    hachidori: hachidori::Hachidori,
    /// What the engine host page last reported.
    status: Mutex<Option<HostStatus>>,
    /// Counts hachidori_start calls, so a start's timeout can tell whether it is still the latest.
    starts: AtomicU64,
}

/// How long the host page has to report before the chip says something went wrong.
const HOST_TIMEOUT: Duration = Duration::from_secs(20);

/// EPUB files named on the command line ("Open with Gromit Reader"), until the
/// library page takes them.
struct LaunchFiles(Mutex<Vec<String>>);

/// Setting: link Gromit's Hachidori to the one in the user's browser.
const LINK_SETTING: &str = "hachidori.link";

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
    spine_sizes: Vec<u64>,
    toc: Vec<epub::TocEntry>,
    /// Characters per hour at this book's pace so far, or the reader's overall pace.
    chars_per_hour: Option<f64>,
}

#[tauri::command]
async fn open_book(db: State<'_, Db>, id: String) -> Result<OpenedBook, String> {
    let book = db
        .book(&id)
        .map_err(message)?
        .ok_or("That book is no longer in the library.")?;
    let info = epub::parse(Path::new(&book.path)).map_err(message)?;
    db.touch(&id).map_err(message)?;
    let chars_per_hour = db.chars_per_hour(&id).map_err(message)?;
    Ok(OpenedBook {
        book,
        spine: info.spine,
        spine_sizes: info.spine_sizes,
        toc: info.toc,
        chars_per_hour,
    })
}

#[tauri::command]
fn save_position(db: State<'_, Db>, id: String, position: Position) -> Result<(), String> {
    db.save_position(&id, &position).map_err(message)
}

#[tauri::command]
fn set_book_vertical(db: State<'_, Db>, id: String, vertical: bool) -> Result<(), String> {
    db.set_vertical(&id, vertical).map_err(message)
}

#[tauri::command]
fn list_notes(db: State<'_, Db>, book_id: String) -> Result<Vec<Note>, String> {
    db.notes(&book_id).map_err(message)
}

#[tauri::command]
fn add_note(db: State<'_, Db>, note: NewNote) -> Result<Note, String> {
    db.add_note(&note).map_err(message)
}

#[tauri::command]
fn update_note(db: State<'_, Db>, id: i64, text: String) -> Result<Note, String> {
    db.update_note(id, &text).map_err(message)
}

#[tauri::command]
fn delete_note(db: State<'_, Db>, id: i64) -> Result<(), String> {
    db.delete_note(id).map_err(message)
}

#[tauri::command]
fn get_settings(db: State<'_, Db>) -> Result<Map<String, Value>, String> {
    db.settings().map_err(message)
}

#[tauri::command]
fn set_setting(db: State<'_, Db>, key: String, value: Value) -> Result<(), String> {
    db.set_setting(&key, &value).map_err(message)
}

#[tauri::command]
fn take_launch_files(files: State<'_, LaunchFiles>) -> Vec<String> {
    files.0.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default()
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
    /// False where Chrome extensions cannot load (anywhere but WebView2).
    supported: bool,
    prepared: bool,
    id: Option<String>,
    version: Option<String>,
    link: bool,
    status: Option<HostStatus>,
}

fn link_wanted(db: &Db) -> bool {
    db.setting(LINK_SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true)
}

#[tauri::command]
fn hachidori_info(db: State<'_, Db>, state: State<'_, HachidoriState>) -> HachidoriInfo {
    let p = state.hachidori.prepared.as_ref();
    HachidoriInfo {
        supported: cfg!(windows),
        prepared: p.is_some(),
        id: p.map(|p| p.id.clone()),
        version: p.map(|p| p.version.clone()),
        link: link_wanted(&db),
        status: state.status.lock().ok().and_then(|s| s.clone()),
    }
}

fn set_host_status(app: &AppHandle, status: HostStatus) {
    let state = app.state::<HachidoriState>();
    if let Ok(mut current) = state.status.lock() {
        if current.as_ref() == Some(&status) {
            return;
        }
        *current = Some(status.clone());
    }
    let _ = app.emit_to("main", "hachidori-status", status);
}

/// Opens (or reloads) the hidden window that keeps Hachidori's engine running
/// and linked. The UI calls this once the main page has loaded, by which time
/// WebView2 has finished loading the extension, and again when the link
/// setting changes.
#[tauri::command]
fn hachidori_start(app: AppHandle, db: State<'_, Db>, state: State<'_, HachidoriState>) -> Result<bool, String> {
    let Some(prepared) = &state.hachidori.prepared else {
        return Ok(false);
    };
    let page = format!("gromit/host.html?link={}", if link_wanted(&db) { 1 } else { 0 });
    let url = hachidori::page_url(prepared, &page)
        .parse::<Url>()
        .map_err(|e| e.to_string())?;
    set_host_status(
        &app,
        HostStatus {
            state: "starting".into(),
            detail: String::new(),
            host: String::new(),
        },
    );
    // If the page never reports (the extension wasn't loaded, say), say so
    // instead of "starting" for ever.
    let start = state.starts.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HOST_TIMEOUT);
        let state = handle.state::<HachidoriState>();
        let still_starting = state.starts.load(Ordering::SeqCst) == start
            && state.status.lock().is_ok_and(|s| s.as_ref().is_some_and(|s| s.state == "starting"));
        if still_starting {
            set_host_status(
                &handle,
                HostStatus {
                    state: "error".into(),
                    detail: "Hachidori's engine page never opened. Try Restart Hachidori, or restart Gromit Reader.".into(),
                    host: String::new(),
                },
            );
        }
    });
    if let Some(window) = app.get_webview_window(HOST_WINDOW) {
        window.navigate(url).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    WebviewWindowBuilder::new(&app, HOST_WINDOW, WebviewUrl::External(url))
        .title("Hachidori engine")
        .visible(false)
        .skip_taskbar(true)
        .browser_extensions_enabled(true)
        .on_document_title_changed(|window, title| {
            if let Some(status) = HostStatus::from_title(&title) {
                set_host_status(window.app_handle(), status);
            }
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(true)
}

/// Hachidori's own settings page, in a normal window.
#[tauri::command]
fn open_hachidori_settings(app: AppHandle, state: State<'_, HachidoriState>) -> Result<(), String> {
    let Some(prepared) = &state.hachidori.prepared else {
        return Err(if cfg!(windows) {
            "Hachidori is not set up yet. Run `npm run prepare:hachidori`, then restart Gromit Reader.".into()
        } else {
            "Hachidori needs WebView2, so it only runs on Windows.".into()
        });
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

/// The EPUB files among the command-line arguments.
fn launch_files(args: impl Iterator<Item = String>) -> Vec<String> {
    args.filter(|a| a.to_ascii_lowercase().ends_with(".epub") && Path::new(a).is_file())
        .collect()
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
            // GROMIT_DATA_DIR points the app at another data folder, for
            // development and tests.
            let data_dir = match std::env::var_os("GROMIT_DATA_DIR") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().data_dir()?.join("Gromit Reader"),
            };
            app.manage(Db::open(&data_dir)?);
            app.manage(Archives(Mutex::new(HashMap::new())));
            app.manage(LaunchFiles(Mutex::new(launch_files(std::env::args().skip(1)))));

            let hachidori = hachidori::locate(app.handle());
            let mut main = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Gromit Reader")
                .inner_size(1280.0, 860.0)
                .min_inner_size(960.0, 640.0)
                .decorations(false)
                .browser_extensions_enabled(cfg!(windows));
            if let Some(dir) = &hachidori.extensions_dir {
                main = main.extensions_path(dir);
            }
            main.build()?;
            app.manage(HachidoriState {
                hachidori,
                status: Mutex::new(None),
                starts: AtomicU64::new(0),
            });
            Ok(())
        })
        // The hidden Hachidori windows would otherwise keep the app running
        // after its only visible window is closed.
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            import_books,
            list_books,
            open_book,
            save_position,
            set_book_vertical,
            list_notes,
            add_note,
            update_note,
            delete_note,
            get_settings,
            set_setting,
            take_launch_files,
            log_page,
            reading_log_path,
            hachidori_info,
            hachidori_start,
            open_hachidori_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running Gromit Reader");
}
