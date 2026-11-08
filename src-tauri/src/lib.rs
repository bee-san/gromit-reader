//! Gromit Reader's Tauri app: the windows, the `book://` protocol and
//! Hachidori. Everything else the UI needs goes through `call`, into
//! backend.rs, which the dev server shares.

pub mod anilist;
pub mod anki;
pub mod backend;
pub mod catalog;
pub mod claude;
pub mod comic;
pub mod db;
pub mod enrich;
pub mod epub;
pub mod jiten;
pub mod jiten_anki;
pub mod jiten_manga;
pub mod moe;
pub mod recs;
pub mod smart;
pub mod tidepool;
mod hachidori;
pub mod mining;
pub mod ppocr;
pub mod relay;
pub mod sync;
pub mod tz;

use backend::Backend;
use hachidori::HostStatus;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{http, AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

struct HachidoriState {
    hachidori: hachidori::Hachidori,
    /// What the engine host page last reported.
    status: Mutex<Option<HostStatus>>,
    /// Counts hachidori_start calls, so a start's timeout can tell whether it is still the latest.
    starts: AtomicU64,
}

/// How long the host page has to report before the chip says something went wrong.
const HOST_TIMEOUT: Duration = Duration::from_secs(20);

/// Setting: link Gromit's Hachidori to the one in the user's browser.
const LINK_SETTING: &str = "hachidori.link";
/// Setting: run the built-in relay (when Anki isn't running).
const RELAY_SETTING: &str = "hachidori.relay";

struct RelayStatus(Arc<Mutex<relay::RelayState>>);

#[tauri::command]
fn relay_status(status: State<'_, RelayStatus>) -> relay::RelayState {
    status.0.lock().map(|s| s.clone()).unwrap_or(relay::RelayState::Off)
}

/// Setting: add the pages on screen to cards mined in Manga mode (see mining.rs).
const MINE_SETTING: &str = "anki.mineScreenshot";

struct Mining(Arc<mining::Mining>);

/// Manga mode starts (or stops) wanting to hear of the cards you mine, as
/// "anki-notes-added" events.
#[tauri::command]
fn mining_watch(mining: State<'_, Mining>, on: bool) {
    mining.0.watch(on);
}

#[tauri::command]
fn mining_status(mining: State<'_, Mining>) -> mining::MiningStatus {
    mining.0.status()
}

const HOST_WINDOW: &str = "hachidori-host";
const SETTINGS_WINDOW: &str = "hachidori-settings";

/// Answers the UI's data requests (see backend.rs). Runs off the main thread,
/// since some (OCR, sync, Claude) take a while.
/// Saves an export (highlights as Markdown) where the user picks in a save
/// dialog. The page never names a path, so book content can't write files.
/// False when the dialog was cancelled.
#[tauri::command]
async fn export_text(app: AppHandle, file_name: String, filter: String, extension: String, text: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app.dialog().file().set_file_name(&file_name).add_filter(&filter, &[extension.as_str()]).blocking_save_file();
        let Some(picked) = picked else { return Ok(false) };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("writing {}: {e}", path.display()))?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn call(backend: State<'_, Arc<Backend>>, cmd: String, args: Value) -> Result<Value, String> {
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn_blocking(move || backend.call(&cmd, args).map_err(|e| format!("{e:#}")))
        .await
        .map_err(|e| e.to_string())?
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

fn link_wanted(backend: &Backend) -> bool {
    backend
        .db
        .setting(LINK_SETTING)
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

#[tauri::command]
fn hachidori_info(backend: State<'_, Arc<Backend>>, state: State<'_, HachidoriState>) -> HachidoriInfo {
    let p = state.hachidori.prepared.as_ref();
    HachidoriInfo {
        supported: cfg!(windows),
        prepared: p.is_some(),
        id: p.map(|p| p.id.clone()),
        version: p.map(|p| p.version.clone()),
        link: link_wanted(&backend),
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

/// WebView2's browser arguments, for every window (WebView2 refuses windows that
/// share a data folder but not their arguments). Tauri passes its own, which
/// makes WebView2 ignore WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS, so when that's
/// set it's added to Tauri's here: `--remote-debugging-port=9222` lets DevTools
/// or the end-to-end test (scripts/e2e/windows-smoke.mjs) drive the app.
fn browser_args() -> Option<String> {
    let extra = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").ok().filter(|a| !a.trim().is_empty())?;
    // wry's own defaults (no mini menu, no SmartScreen, autoplay for VN mode's music).
    Some(format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required {extra}"))
}

/// Opens (or reloads) the hidden window that keeps Hachidori's engine running
/// and linked. The UI calls this once the main page has loaded, by which time
/// WebView2 has finished loading the extension, and again when the link
/// setting changes.
///
/// Async, like every command that builds a window: a synchronous command runs
/// on the main thread, where building a WebView2 window deadlocks (wry#583),
/// and every IPC call after it hangs.
#[tauri::command]
async fn hachidori_start(
    app: AppHandle,
    backend: State<'_, Arc<Backend>>,
    state: State<'_, HachidoriState>,
) -> Result<bool, String> {
    let Some(prepared) = &state.hachidori.prepared else {
        return Ok(false);
    };
    let page = format!("gromit/host.html?link={}", if link_wanted(&backend) { 1 } else { 0 });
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
    let mut host = WebviewWindowBuilder::new(&app, HOST_WINDOW, WebviewUrl::External(url))
        .title("Hachidori engine")
        .visible(false)
        .skip_taskbar(true)
        .browser_extensions_enabled(true)
        .on_document_title_changed(|window, title| {
            if let Some(status) = HostStatus::from_title(&title) {
                set_host_status(window.app_handle(), status);
            }
        });
    if let Some(args) = browser_args() {
        host = host.additional_browser_args(&args);
    }
    host.build().map_err(|e| e.to_string())?;
    Ok(true)
}

/// Hachidori's own settings page, in a normal window. Async for the same reason as hachidori_start.
#[tauri::command]
async fn open_hachidori_settings(app: AppHandle, state: State<'_, HachidoriState>) -> Result<(), String> {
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
    let mut window = WebviewWindowBuilder::new(&app, SETTINGS_WINDOW, WebviewUrl::External(url))
        .title("Hachidori settings — Gromit Reader")
        .inner_size(1100.0, 820.0)
        .browser_extensions_enabled(true);
    if let Some(args) = browser_args() {
        window = window.additional_browser_args(&args);
    }
    window.build().map_err(|e| e.to_string())?;
    Ok(())
}

/// Answers a `book://` request: a file from inside a book (see Backend::serve_range).
fn serve_book(backend: &Backend, path: &str, range: Option<&str>) -> http::Response<Vec<u8>> {
    let response = http::Response::builder()
        .header("Access-Control-Allow-Origin", "*")
        .header("Access-Control-Expose-Headers", "Content-Range, Accept-Ranges");
    let built = match backend.serve_range(path, range) {
        Ok(served) => {
            let response = response.header(http::header::CONTENT_TYPE, served.mime).header("Accept-Ranges", "bytes");
            match served.range {
                Some((start, end, total)) => response
                    .status(http::StatusCode::PARTIAL_CONTENT)
                    .header("Content-Range", format!("bytes {start}-{end}/{total}"))
                    .body(served.bytes),
                None => response.body(served.bytes),
            }
        }
        Err(e) => response
            .status(http::StatusCode::NOT_FOUND)
            .header(http::header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(format!("{e:#}").into_bytes()),
    };
    built.expect("valid response")
}

/// The books among command-line arguments.
fn launch_files(args: impl Iterator<Item = String>) -> Vec<String> {
    args.filter(|a| backend::format_of(Path::new(a)).is_some() && Path::new(a).is_file())
        .collect()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // A second launch (opening another book from Explorer) hands its files to this one.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let files = launch_files(argv.into_iter().skip(1));
            if !files.is_empty() {
                let _ = app.emit_to("main", "open-files", files);
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // Answered off the main thread: a page image is read from a zip, and a
        // catalog cover may come from mokuro.moe, and neither should hold up the window.
        .register_asynchronous_uri_scheme_protocol("book", |ctx, request, responder| {
            let backend = ctx.app_handle().state::<Arc<Backend>>().inner().clone();
            let path = request.uri().path().to_string();
            let range = request.headers().get(http::header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
            tauri::async_runtime::spawn_blocking(move || responder.respond(serve_book(&backend, &path, range.as_deref())));
        })
        .setup(|app| {
            // GROMIT_DATA_DIR points the app at another data folder, for
            // development and tests.
            let data_dir = match std::env::var_os("GROMIT_DATA_DIR") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().data_dir()?.join("Gromit Reader"),
            };
            let backend = Backend::open(data_dir)?;
            if let Ok(mut files) = backend.launch_files.lock() {
                *files = launch_files(std::env::args().skip(1));
            }
            let backend = Arc::new(backend);
            backend.start_smart();
            let for_relay = backend.clone();
            let setting = move |key: &str| for_relay.db.setting(key).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true);
            app.manage(RelayStatus(relay::supervise(move || setting(RELAY_SETTING) && setting(LINK_SETTING))));
            let (for_enabled, for_url, handle) = (backend.clone(), backend.clone(), app.handle().clone());
            app.manage(Mining(mining::Mining::start(
                move || for_enabled.db.setting(MINE_SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true),
                move || {
                    for_url
                        .db
                        .setting("anki.url")
                        .ok()
                        .flatten()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_else(|| anki::DEFAULT_URL.into())
                },
                move |notes| {
                    let _ = handle.emit_to("main", "anki-notes-added", notes);
                },
            )));
            app.manage(backend);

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
            if let Some(args) = browser_args() {
                main = main.additional_browser_args(&args);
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
            call,
            hachidori_info,
            hachidori_start,
            open_hachidori_settings,
            relay_status,
            mining_watch,
            mining_status,
            export_text
        ])
        .run(tauri::generate_context!())
        .expect("error while running Gromit Reader");
}
