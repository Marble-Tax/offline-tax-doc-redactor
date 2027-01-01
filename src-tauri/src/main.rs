#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{anyhow, Context, Result};
use redactor_core::{
    export::Style,
    model::Model,
    pdfium::{self, PasswordRequired, Rect},
    rules::Category,
    session::{Exported, View},
    vault::{restore, Record, Restored, Vault},
    Session,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{ipc::Response, AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

struct App {
    session: Mutex<Session>,
    /// Loaded on first use; doubles as the "one analysis at a time" lock.
    model: Mutex<Option<Model>>,
    vault: Vault,
    model_dir: PathBuf,
}

/// Errors cross to the window as plain sentences.
type Reply<T> = std::result::Result<T, String>;

fn say(e: anyhow::Error) -> String {
    format!("{e:#}")
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize)]
struct Failed {
    path: PathBuf,
    name: String,
    needs_password: bool,
    message: String,
}

#[tauri::command(async)]
fn pick_files(app: AppHandle) -> Vec<PathBuf> {
    let picked = app.dialog().file().add_filter("PDF", &["pdf"]).blocking_pick_files();
    picked.unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect()
}

#[tauri::command(async)]
fn add_files(app: AppHandle, state: State<App>, paths: Vec<PathBuf>, password: Option<String>) -> Reply<Vec<Failed>> {
    let mut model = lock(&state.model);
    if model.is_none() {
        let _ = app.emit("loading-model", ());
        *model = Some(Model::load(&state.model_dir).map_err(say)?);
    }
    let mut failed = vec![];
    for path in paths {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let read = std::fs::read(&path)
            .context("the file could not be opened")
            .and_then(|b| Session::read(&name, &b, password.as_deref(), model.as_mut(), &|p| drop(app.emit("progress", p))));
        match read {
            Ok(doc) => drop(lock(&state.session).insert(doc)),
            Err(e) => failed.push(Failed { path, name, needs_password: e.is::<PasswordRequired>(), message: say(e) }),
        }
    }
    Ok(failed)
}

#[tauri::command(async)]
fn view(state: State<App>) -> View {
    lock(&state.session).view()
}

#[tauri::command(async)]
fn page_image(state: State<App>, doc: u32, page: usize, scale: f32) -> Reply<Response> {
    lock(&state.session).render(doc, page, scale).map(Response::new).map_err(say)
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Edit {
    Category { category: Category, on: bool },
    Label { label: String, on: bool },
    Mark { id: String, on: bool },
    AddTerm { text: String, category: Category },
    RemoveTerm { text: String },
    AddBox { doc: u32, page: usize, rect: Rect, category: Category, spread: bool },
    RemoveBox { id: u32 },
    Reviewed { doc: u32, page: usize, on: bool },
    RemoveDoc { doc: u32 },
    Clear,
}

#[tauri::command(async)]
fn edit(state: State<App>, edit: Edit) -> Reply<View> {
    let mut s = lock(&state.session);
    let done: Result<()> = match edit {
        Edit::Category { category, on } => Ok(s.set_category(category, on)),
        Edit::Label { label, on } => Ok(s.set_label(&label, on)),
        Edit::Mark { id, on } => Ok(s.set_mark(&id, on)),
        Edit::AddTerm { text, category } => s.add_term(&text, category),
        Edit::RemoveTerm { text } => Ok(s.remove_term(&text)),
        Edit::AddBox { doc, page, rect, category, spread } => s.add_box(doc, page, rect, category, spread),
        Edit::RemoveBox { id } => Ok(s.remove_box(id)),
        Edit::Reviewed { doc, page, on } => s.set_reviewed(doc, page, on),
        Edit::RemoveDoc { doc } => Ok(s.remove(doc)),
        Edit::Clear => Ok(*s = Session::default()),
    };
    done.map_err(say)?;
    Ok(s.view())
}

/// None when the user cancels the folder picker.
#[tauri::command(async)]
fn export(app: AppHandle, state: State<App>, style: Style) -> Reply<Option<Exported>> {
    let Some(dir) = app.dialog().file().set_title("Choose where to save the redacted files").blocking_pick_folder() else {
        return Ok(None);
    };
    let dir = dir.into_path().map_err(|e| e.to_string())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (done, record) = lock(&state.session).export(&dir, style, now).map_err(say)?;
    if let Some(r) = record {
        state.vault.save(&r).context("The redacted files were saved, but the key for restoring names was not").map_err(say)?;
    }
    if let Some(f) = done.files.first() {
        let _ = app.opener().reveal_item_in_dir(f);
    }
    Ok(Some(done))
}

#[derive(Serialize)]
struct RecordInfo {
    id: String,
    name: String,
    created: u64,
    labels: usize,
}

#[tauri::command(async)]
fn records(state: State<App>) -> Reply<Vec<RecordInfo>> {
    let all: Vec<Record> = state.vault.list().map_err(say)?;
    Ok(all.into_iter().map(|r| RecordInfo { id: r.id, name: r.name, created: r.created, labels: r.values.len() }).collect())
}

#[tauri::command(async)]
fn delete_record(state: State<App>, id: String) -> Reply<()> {
    state.vault.delete(&id).map_err(say)
}

#[tauri::command(async)]
fn restore_text(state: State<App>, id: String, text: String) -> Reply<Restored> {
    Ok(restore(&text, &state.vault.load(&id).map_err(say)?.values))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<[u8; 32]> {
    let s = s.trim();
    let v: Vec<u8> = (0..s.len() / 2).map(|i| s.get(i * 2..i * 2 + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect::<Option<_>>()?;
    v.try_into().ok()
}

/// The vault key lives in Keychain (Mac) or Credential Manager (Windows).
#[cfg(any(windows, target_os = "macos"))]
fn vault_key(_: &Path) -> Result<[u8; 32]> {
    let entry = keyring::Entry::new("Offline Tax Doc Redactor", "label-key")?;
    match entry.get_password() {
        Ok(s) => unhex(&s).ok_or_else(|| anyhow!("the stored key is damaged")),
        Err(keyring::Error::NoEntry) => {
            let key = redactor_core::vault::random()?;
            entry.set_password(&hex(&key))?;
            Ok(key)
        }
        Err(e) => Err(e.into()),
    }
}

/// Linux is for development only: the key sits beside the data.
#[cfg(not(any(windows, target_os = "macos")))]
fn vault_key(dir: &Path) -> Result<[u8; 32]> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = dir.join("dev-key");
    if let Ok(s) = std::fs::read_to_string(&path) {
        return unhex(&s).ok_or_else(|| anyhow!("the stored key is damaged"));
    }
    let key = redactor_core::vault::random()?;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    std::io::Write::write_all(&mut f, hex(&key).as_bytes())?;
    Ok(key)
}

fn setup(app: &tauri::App) -> Result<App> {
    let res = app.path().resource_dir()?;
    let lib = if cfg!(windows) { "pdfium.dll" } else if cfg!(target_os = "macos") { "libpdfium.dylib" } else { "libpdfium.so" };
    pdfium::init(&res.join("pdfium").join(lib))?;
    let data = app.path().app_local_data_dir()?;
    std::fs::create_dir_all(&data)?;
    let vault = Vault::open(&data.join("vault"), vault_key(&data).context("the system keychain is not available")?)?;
    Ok(App { session: Mutex::default(), model: Mutex::new(None), vault, model_dir: res.join("model") })
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // For build checks: prove the installed app can load everything.
            if std::env::args().any(|a| a == "--self-test") {
                let result = setup(app).and_then(|s| Model::load(&s.model_dir).map(drop));
                if let Some(out) = std::env::var_os("SELF_TEST_OUT") {
                    std::fs::write(out, result.as_ref().map_or_else(|e| format!("FAILED {e:#}"), |_| "OK".into()))?;
                }
                std::process::exit(result.is_err() as i32);
            }
            let state = setup(app).inspect_err(|e| {
                app.dialog().message(format!("{e:#}")).title("Offline Tax Doc Redactor can't start").blocking_show();
            })?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![pick_files, add_files, view, page_image, edit, export, records, delete_record, restore_text])
        .run(tauri::generate_context!())
        .expect("Offline Tax Doc Redactor could not start");
}
