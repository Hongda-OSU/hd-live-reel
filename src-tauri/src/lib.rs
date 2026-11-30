pub mod clips;
pub mod ffmpeg;
pub mod iphone;
pub mod music;
pub mod project;
pub mod render;
pub mod select;
mod sidecar;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

/// File of the project the window is editing.
struct CurrentProject(Mutex<Option<PathBuf>>);

/// The preview being rendered. Files are numbered so a stale render
/// never overwrites or deletes a newer one, and a new render stops the
/// one before it, which only competed with it for the CPU.
struct Previews {
    /// When the app started, in ms: numbering restarts at every launch,
    /// so this keeps names unique and later launches sorting later.
    launch: u128,
    count: AtomicU64,
    running: Mutex<Arc<AtomicBool>>,
}

/// File name of preview `n` of the launch at `launch` ms. Names sort in
/// the order they were made, across launches too, so deleting the ones
/// that sort before a finished preview clears every older file,
/// including those a previous run left behind.
fn preview_name(launch: u128, n: u64) -> String {
    format!("preview-{launch:015}-{n:06}.mp4")
}

/// Set by `cancel_export` to stop the export in progress.
struct ExportCancel(Arc<AtomicBool>);

/// Counts window moves and resizes, so only the last of a burst saves.
static WINDOW_CHANGES: AtomicU64 = AtomicU64::new(0);

/// Quiet time after moving or resizing the window before it is saved.
const WINDOW_SAVE_DELAY: Duration = Duration::from_millis(500);

/// Least time between `export-progress` events.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

fn project_store(app: &AppHandle) -> Result<project::Store, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(project::Store::new(dir))
}

fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_cache_dir().map_err(|e| e.to_string())
}

/// Where the only copies of media live (iPhone downloads, imported music):
/// Application Support, which macOS never clears, unlike the cache.
fn media_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

/// Runs slow work (FFmpeg, the photos helper) off the main thread.
async fn blocking<T, F>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

/// Reopens the last project (or starts a new one) and makes it current.
#[tauri::command]
async fn load_project(
    app: AppHandle,
    current: State<'_, CurrentProject>,
) -> Result<project::Project, String> {
    let (path, project) = project_store(&app)?.open_last()?;
    open_project(&app, &current, path, project).await
}

/// Makes the project at `path` current. Whatever macOS cleared from the
/// cache is put back first (see `clips::restore`), which can take a few
/// seconds; text images that are gone are dropped for the frontend to
/// draw again. Copies of media no project uses are deleted, but only
/// while every project file opens: `open_last` swaps one that doesn't
/// for an empty one, and the file left behind still needs its originals
/// and music. Originals are kept while the opened project has no clips.
async fn open_project(
    app: &AppHandle,
    current: &CurrentProject,
    path: PathBuf,
    mut project: project::Project,
) -> Result<project::Project, String> {
    let store = project_store(app)?;
    let (cache, media) = (cache_dir(app)?, media_dir(app)?);
    let save_to = path.clone();
    let project = blocking(move || {
        let mut changed = clips::restore(&mut project.clips, &cache, &media.join("originals"))?;
        changed |= music::restore(&mut project.audio.music_path, &cache, &media)?;
        changed |= project.forget_missing_images();
        changed |= project.retire_old_mark();
        if changed {
            project::save(&save_to, &project)?;
        }
        // Housekeeping only; a file in use elsewhere stays for next time.
        if store.has_unreadable_other(&save_to) {
            return Ok(project);
        }
        let all = store.projects();
        let used: Vec<&Path> = all.iter().flat_map(|(_, p)| p.media()).collect();
        if !project.clips.is_empty() {
            let _ = clips::prune(&media.join("originals"), &used);
        }
        let _ = clips::prune(&media.join("music"), &used);
        Ok(project)
    })
    .await?;
    let left = current.0.lock().unwrap().replace(path.clone());
    if let Some(left) = left.filter(|left| *left != path) {
        discard_if_untouched(&left);
    }
    Ok(project)
}

/// Deletes a project file that was left with no clips and no name: a
/// new project nobody used, which the list of reels needn't show.
fn discard_if_untouched(path: &Path) {
    if project::load(path).is_ok_and(|p| p.clips.is_empty() && p.name.trim().is_empty()) {
        let _ = std::fs::remove_file(path);
    }
}

/// What the 打开最近的片子 menu lists for one project file.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Reel {
    id: String,
    name: String,
    /// When the first and last clips were taken (ISO 8601, UTC).
    first_taken: Option<String>,
    last_taken: Option<String>,
    current: bool,
}

/// Every project that opens, newest trip first.
#[tauri::command]
fn list_reels(app: AppHandle, current: State<CurrentProject>) -> Result<Vec<Reel>, String> {
    let open = current.0.lock().unwrap().clone();
    Ok(project_store(&app)?
        .projects()
        .into_iter()
        .map(|(path, project)| Reel {
            id: project::id_of(&path),
            first_taken: project.first_taken().map(str::to_string),
            last_taken: project.last_taken().map(str::to_string),
            current: open.as_deref() == Some(path.as_path()),
            name: project.name,
        })
        .collect())
}

/// Starts a new, empty project from the user's kept settings.
#[tauri::command]
async fn new_reel(
    app: AppHandle,
    current: State<'_, CurrentProject>,
) -> Result<project::Project, String> {
    let (path, project) = project_store(&app)?.create()?;
    open_project(&app, &current, path, project).await
}

/// Opens the project `id` from the list of reels.
#[tauri::command]
async fn open_reel(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    id: String,
) -> Result<project::Project, String> {
    let (path, project) = project_store(&app)?.open(&id)?;
    open_project(&app, &current, path, project).await
}

/// Deletes project `id`; its media goes at the next open if no other
/// project uses it. Deleting the open project opens the next in the list,
/// or a new one, and returns it.
#[tauri::command]
async fn delete_reel(
    app: AppHandle,
    current: State<'_, CurrentProject>,
    id: String,
) -> Result<Option<project::Project>, String> {
    let store = project_store(&app)?;
    let path = store.path_of(&id)?;
    let was_open = current.0.lock().unwrap().as_deref() == Some(path.as_path());
    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    if !was_open {
        return Ok(None);
    }
    *current.0.lock().unwrap() = None;
    let (path, project) = match store.projects().into_iter().next() {
        Some((path, project)) => {
            store.remember(&path)?;
            (path, project)
        }
        None => store.create()?,
    };
    open_project(&app, &current, path, project).await.map(Some)
}

/// Writes the frontend's copy over the current project file.
#[tauri::command]
fn save_project(current: State<CurrentProject>, project: project::Project) -> Result<(), String> {
    let current = current.0.lock().unwrap();
    let path = current.as_ref().ok_or("no project is open")?;
    project::save(path, &project)
}

/// Photos, videos and Live Photos on the connected iPhone, newest first.
/// A new project's settings, for resetting the open one's:
/// the user's kept settings, or the built-in ones when `factory`.
#[tauri::command]
fn default_project(app: AppHandle, factory: bool) -> Result<project::Project, String> {
    if factory {
        return Ok(project::Project::default());
    }
    Ok(project_store(&app)?.defaults())
}

/// Keeps `project`'s settings as where new projects start.
#[tauri::command]
fn save_defaults(app: AppHandle, project: project::Project) -> Result<(), String> {
    project_store(&app)?.save_defaults(&project)
}

#[tauri::command]
async fn list_iphone_media() -> Result<Vec<iphone::MediaItem>, String> {
    blocking(|| iphone::list().map_err(|e| e.to_string())).await
}

/// JPEG thumbnails for iPhone items and added files, cached under the app
/// cache dir.
#[tauri::command]
async fn thumbnails(app: AppHandle, ids: Vec<String>) -> Result<Vec<iphone::Thumbnail>, String> {
    let cache = cache_dir(&app)?;
    blocking(move || clips::thumbnails(&ids, &cache)).await
}

/// Picks about `target_seconds` of `items` (the days or scenes chosen in
/// the picker) by Vision scores of their thumbnails; returns a verdict per
/// usable item, in capture order. Plain photos have no motion and are left
/// out; selfies and portraits only count with `people`.
#[tauri::command]
async fn ai_select(
    app: AppHandle,
    items: Vec<iphone::MediaItem>,
    target_seconds: f64,
    people: bool,
) -> Result<Vec<select::Verdict>, String> {
    let cache = cache_dir(&app)?;
    blocking(move || {
        let items: Vec<_> = items
            .into_iter()
            .filter(|item| item.kind != iphone::MediaKind::Photo)
            .collect();
        let ids: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
        let thumbs = clips::thumbnails(&ids, &cache)?;
        let (items, paths): (Vec<_>, Vec<_>) = items
            .into_iter()
            .filter_map(|item| {
                let path = thumbs.iter().find(|t| t.id == item.id)?.path.clone()?;
                Some((item, path))
            })
            .unzip();
        let scores = iphone::score(&paths).map_err(|e| e.to_string())?;
        let ids: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
        let lengths = iphone::durations(&ids, &cache.join("durations.json"));
        let candidates: Vec<select::Candidate> = items
            .into_iter()
            .zip(scores)
            .filter_map(|(item, score)| {
                Some(select::Candidate {
                    duration: lengths.get(&item.id).copied(),
                    id: item.id,
                    kind: item.kind,
                    taken_at: item.created_at,
                    score: score?,
                })
            })
            .collect();
        Ok(select::select(&candidates, target_seconds, people))
    })
    .await
}

/// Downloads and prepares iPhone items as clips. Emits `clips-progress`.
#[tauri::command]
async fn add_iphone_clips(app: AppHandle, ids: Vec<String>) -> Result<Vec<project::Clip>, String> {
    let (cache, media) = (cache_dir(&app)?, media_dir(&app)?);
    blocking(move || {
        clips::add_from_iphone(&ids, &cache, &media.join("originals"), |progress| {
            let _ = app.emit("clips-progress", progress);
        })
    })
    .await
}

/// Prepares video files, Live Photo pairs and folders from the Mac as
/// clips. Emits `clips-progress`.
#[tauri::command]
async fn add_file_clips(app: AppHandle, paths: Vec<PathBuf>) -> Result<clips::Added, String> {
    let cache = cache_dir(&app)?;
    blocking(move || {
        clips::add_from_files(&paths, &cache, |progress| {
            let _ = app.emit("clips-progress", progress);
        })
    })
    .await
}

/// The uncropped picture of `clip` at `at` seconds into it, for the crop
/// picker.
#[tauri::command]
async fn crop_frame(app: AppHandle, clip: project::Clip, at: f64) -> Result<PathBuf, String> {
    let cache = cache_dir(&app)?;
    blocking(move || clips::crop_frame(&clip, at, &cache)).await
}

/// Normalizes a chosen music file into Application Support; returns the
/// stored path.
#[tauri::command]
async fn import_music(app: AppHandle, path: PathBuf) -> Result<PathBuf, String> {
    let media = media_dir(&app)?;
    blocking(move || music::import(&path, &media)).await
}

/// Stores the title PNG the frontend laid out; returns its path.
#[tauri::command]
fn save_title_image(app: AppHandle, png: Vec<u8>) -> Result<PathBuf, String> {
    render::save_title_image(&png, &cache_dir(&app)?)
}

/// Renders a low-res preview of `project` and returns the file to play.
/// A newer call stops this one, which then fails with `render::CANCELLED`.
#[tauri::command]
async fn render_preview(
    app: AppHandle,
    previews: State<'_, Previews>,
    project: project::Project,
) -> Result<PathBuf, String> {
    let n = previews.count.fetch_add(1, Ordering::SeqCst);
    let cancel = Arc::new(AtomicBool::new(false));
    let before = std::mem::replace(&mut *previews.running.lock().unwrap(), cancel.clone());
    before.store(true, Ordering::SeqCst);
    let dir = cache_dir(&app)?.join("previews");
    let out = dir.join(preview_name(previews.launch, n));
    blocking(move || {
        render::preview(&project, &out, &cancel)?;
        // Drop older previews; newer ones may still be in flight.
        for entry in std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let path = entry.path();
            if path.file_name() < out.file_name() {
                let _ = std::fs::remove_file(path);
            }
        }
        Ok(out)
    })
    .await
}

/// Renders the full-quality MP4 into the project's export folder (by
/// default `~/Movies/HD Live Reel/`), emitting
/// `export-progress` (0 to 1). A cancelled export fails with
/// `render::CANCELLED`.
#[tauri::command]
async fn export_video(
    app: AppHandle,
    cancel: State<'_, ExportCancel>,
    project: project::Project,
) -> Result<PathBuf, String> {
    let default = app
        .path()
        .video_dir()
        .map_err(|e| e.to_string())?
        .join("HD Live Reel");
    let cancel = cancel.0.clone();
    cancel.store(false, Ordering::SeqCst);
    blocking(move || {
        let dir = render::export_dir(project.output.folder.as_deref(), &default)?;
        let out = render::export_path(&dir, &project.name);
        let mut last = Instant::now();
        render::export(&project, &out, &cancel, |progress| {
            if last.elapsed() >= PROGRESS_INTERVAL {
                last = Instant::now();
                let _ = app.emit("export-progress", progress);
            }
        })?;
        Ok(out)
    })
    .await
}

/// Stops the export in progress, if any.
#[tauri::command]
fn cancel_export(cancel: State<ExportCancel>) {
    cancel.0.store(true, Ordering::SeqCst);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // Reopens the window where it was last closed, on the same screen.
        .plugin(tauri_plugin_window_state::Builder::default().build())
        // The plugin saves only as the app exits, and quitting did not get
        // there; saving once a move or resize settles does not depend on it.
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                let change = WINDOW_CHANGES.fetch_add(1, Ordering::Relaxed) + 1;
                let app = window.app_handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(WINDOW_SAVE_DELAY);
                    if WINDOW_CHANGES.load(Ordering::Relaxed) == change {
                        let _ = app.save_window_state(StateFlags::all());
                    }
                });
            }
        })
        .manage(CurrentProject(Mutex::new(None)))
        .manage(Previews {
            launch: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis()),
            count: AtomicU64::new(0),
            running: Mutex::new(Arc::new(AtomicBool::new(false))),
        })
        .manage(ExportCancel(Arc::new(AtomicBool::new(false))))
        .invoke_handler(tauri::generate_handler![
            load_project,
            save_project,
            list_reels,
            new_reel,
            open_reel,
            delete_reel,
            default_project,
            save_defaults,
            list_iphone_media,
            thumbnails,
            add_iphone_clips,
            add_file_clips,
            ai_select,
            crop_frame,
            import_music,
            save_title_image,
            render_preview,
            export_video,
            cancel_export
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::preview_name;

    #[test]
    fn preview_names_sort_in_the_order_they_were_made() {
        let names = [
            "preview-000050.mp4".to_string(), // before launches were named
            preview_name(1_795_000_000_000, 7),
            preview_name(1_795_000_000_000, 12),
            preview_name(1_795_000_900_000, 0),
        ];
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(sorted, names);
    }
}
