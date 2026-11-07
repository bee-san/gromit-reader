//! Hachidori inside Gromit Reader.
//!
//! `npm run prepare:hachidori` downloads Hachidori's Chrome release into
//! src-tauri/extensions/hachidori, gives it a fixed key (so its ID, dictionaries
//! and settings survive updates) and copies in src-tauri/hachidori-addon/gromit/,
//! our page that runs Hachidori's dictionary engine. WebView2 loads every folder
//! in extensions/ as an unpacked extension, and Hachidori's content script then
//! puts the real Hachidori pop-up on the reader page.
//!
//! WebView2 has no chrome.offscreen, so Hachidori cannot start its engine by
//! itself. A hidden window keeps our page (gromit/host.html) open on the
//! extension's origin; it runs the engine in a frame, as chidoripop does.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Prepared {
    pub id: String,
    pub version: String,
}

pub struct Hachidori {
    pub extensions_dir: Option<PathBuf>,
    pub prepared: Option<Prepared>,
}

/// Finds the prepared extension: next to the installed app, or in the source
/// tree during development.
pub fn locate(app: &AppHandle) -> Hachidori {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        roots.push(resources);
    }
    if cfg!(debug_assertions) {
        roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    }
    for root in roots {
        let extensions = root.join("extensions");
        if extensions.join("hachidori").join("manifest.json").is_file() {
            let prepared = std::fs::read_to_string(root.join("hachidori.json"))
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok());
            return Hachidori {
                extensions_dir: Some(extensions),
                prepared,
            };
        }
    }
    Hachidori {
        extensions_dir: None,
        prepared: None,
    }
}

pub fn page_url(prepared: &Prepared, page: &str) -> String {
    format!("chrome-extension://{}/{}", prepared.id, page)
}
