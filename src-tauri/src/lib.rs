use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::io::AsyncWriteExt;

const REPO: &str = "NexozDeveloper/ProjectOLDR-Launcher";
const ASSET: &str = "ProjectOLDR.exe";

#[derive(Default)]
struct AppState {
    file: Mutex<Option<PathBuf>>,
    busy: AtomicBool,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

struct Target {
    version: String,
    url: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(tag = "stage", rename_all = "lowercase")]
enum Progress {
    Checking,
    Downloading {
        version: String,
        downloaded: u64,
        total: u64,
        speed: f64,
    },
    Verifying,
    Done {
        version: String,
        path: String,
        verified: bool,
    },
    Failed {
        message: String,
    },
}

fn report(app: &AppHandle, progress: Progress) {
    let _ = app.emit("progress", progress);
}

fn network_error(error: reqwest::Error) -> String {
    if error.is_timeout() || error.is_connect() {
        "Could not reach GitHub. Check your internet connection and try again.".to_string()
    } else {
        format!("The download failed: {error}")
    }
}

async fn latest_release(client: &reqwest::Client) -> Option<Target> {
    let release: Release = client
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;

    let version = release.tag_name;
    let asset = release.assets.into_iter().find(|a| a.name == ASSET)?;

    Some(Target {
        version,
        url: asset.browser_download_url,
        size: asset.size,
        digest: asset.digest,
    })
}

fn destination(folder: &Path) -> PathBuf {
    let preferred = folder.join(ASSET);
    if !preferred.exists() || std::fs::remove_file(&preferred).is_ok() {
        return preferred;
    }

    for index in 1..100 {
        let candidate = folder.join(format!("ProjectOLDR ({index}).exe"));
        if !candidate.exists() {
            return candidate;
        }
    }

    preferred
}

async fn save(app: &AppHandle, client: &reqwest::Client, target: &Target, part: &Path) -> Result<String, String> {
    let response = client
        .get(&target.url)
        .send()
        .await
        .map_err(network_error)?
        .error_for_status()
        .map_err(network_error)?;

    let total = response.content_length().unwrap_or(target.size);
    let mut stream = response.bytes_stream();
    let mut file = tokio::fs::File::create(part)
        .await
        .map_err(|e| format!("Could not create the file: {e}"))?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_report: Option<Instant> = None;

    loop {
        let next = tokio::time::timeout(Duration::from_secs(30), stream.next())
            .await
            .map_err(|_| "The download stopped responding. Please try again.".to_string())?;

        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk.map_err(network_error)?;

        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Could not write the file: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        if last_report.map_or(true, |t| t.elapsed() >= Duration::from_millis(100)) {
            let seconds = started.elapsed().as_secs_f64().max(0.001);
            report(
                app,
                Progress::Downloading {
                    version: target.version.clone(),
                    downloaded,
                    total,
                    speed: downloaded as f64 / seconds,
                },
            );
            last_report = Some(Instant::now());
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("Could not write the file: {e}"))?;

    if total > 0 && downloaded != total {
        return Err("The download is incomplete. Please try again.".to_string());
    }

    report(
        app,
        Progress::Downloading {
            version: target.version.clone(),
            downloaded,
            total: downloaded,
            speed: 0.0,
        },
    );

    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

async fn download(app: &AppHandle) -> Result<(), String> {
    report(app, Progress::Checking);

    let client = reqwest::Client::builder()
        .user_agent(concat!("ProjectOLDR-Downloader/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(network_error)?;

    let target = latest_release(&client).await.unwrap_or_else(|| Target {
        version: "latest".to_string(),
        url: format!("https://github.com/{REPO}/releases/latest/download/{ASSET}"),
        size: 0,
        digest: None,
    });

    let folder = app
        .path()
        .download_dir()
        .map_err(|e| format!("Could not find your Downloads folder: {e}"))?;
    std::fs::create_dir_all(&folder).map_err(|e| format!("Could not open your Downloads folder: {e}"))?;
    let part = folder.join(format!("{ASSET}.part"));

    let hash = match save(app, &client, &target, &part).await {
        Ok(hash) => hash,
        Err(message) => {
            let _ = std::fs::remove_file(&part);
            return Err(message);
        }
    };

    report(app, Progress::Verifying);

    let expected = target.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
    if let Some(expected) = expected {
        if !hash.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&part);
            return Err("The file does not match the published checksum, so it was deleted.".to_string());
        }
    }

    let file = destination(&folder);
    std::fs::rename(&part, &file).map_err(|e| format!("Could not save ProjectOLDR.exe: {e}"))?;

    if let Ok(mut stored) = app.state::<AppState>().file.lock() {
        *stored = Some(file.clone());
    }

    report(
        app,
        Progress::Done {
            version: target.version,
            path: file.display().to_string(),
            verified: expected.is_some(),
        },
    );
    Ok(())
}

fn downloaded_file(state: &State<AppState>) -> Result<PathBuf, String> {
    state
        .file
        .lock()
        .ok()
        .and_then(|f| f.clone())
        .filter(|f| f.exists())
        .ok_or_else(|| "ProjectOLDR.exe was not found. Download it again.".to_string())
}

#[tauri::command]
fn start(app: AppHandle) {
    if app.state::<AppState>().busy.swap(true, Ordering::SeqCst) {
        return;
    }

    tauri::async_runtime::spawn(async move {
        if let Err(message) = download(&app).await {
            report(&app, Progress::Failed { message });
        }
        app.state::<AppState>().busy.store(false, Ordering::SeqCst);
    });
}

#[tauri::command]
fn launch(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let file = downloaded_file(&state)?;
    let mut command = Command::new(&file);
    if let Some(folder) = file.parent() {
        command.current_dir(folder);
    }
    command
        .spawn()
        .map_err(|e| format!("Could not start ProjectOLDR: {e}"))?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn show_in_folder(state: State<AppState>) -> Result<(), String> {
    let file = downloaded_file(&state)?;
    open_explorer_at(&file)
}

#[cfg(windows)]
fn open_explorer_at(file: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", file.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open the folder: {e}"))
}

#[cfg(not(windows))]
fn open_explorer_at(_file: &Path) -> Result<(), String> {
    Err("Only available on Windows.".to_string())
}

#[tauri::command]
fn open_releases() {
    let _ = Command::new("explorer.exe")
        .arg(format!("https://github.com/{REPO}/releases/latest"))
        .spawn();
}

#[tauri::command]
fn minimize(window: WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
fn close_app(app: AppHandle) {
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            start,
            launch,
            show_in_folder,
            open_releases,
            minimize,
            close_app
        ])
        .run(tauri::generate_context!())
        .expect("failed to start ProjectOLDR Downloader");
}
