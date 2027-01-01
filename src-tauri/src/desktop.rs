//! Desktop feature boundary; the headless engine remains usable without this feature.
#[path = "desktop_tags.rs"]
mod tags;
#[path = "desktop_session.rs"]
mod session;
#[path = "desktop_lyrics.rs"]
mod lyrics;
#[path = "desktop_wave.rs"]
mod waves;
#[path="desktop_context.rs"]
mod context;
#[path="desktop_profiles.rs"] mod profiles;
#[path="desktop_history.rs"] mod history;
#[path="desktop_companion.rs"] mod companion;
#[path="desktop_compact.rs"] mod compact;
#[path="desktop_import.rs"] mod import;
#[path="desktop_phase4.rs"] mod phase4;
#[path="desktop_capsule.rs"] mod capsules;
use crate::{AudioEngineHandle, AudioEvent, QueueTrack, TrackSource};
use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, ItemKey},
};
use rusqlite::{params, Connection};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tags::MetadataPatch;
use tauri::{Emitter, Manager, State};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LibraryTrack {
    #[serde(flatten)]
    track: QueueTrack,
    codec: String,
    sample_rate: u32,
    bit_depth: u8,
    bitrate: u32,
    #[serde(default)]
    file_size: u64,
    #[serde(default)]
    track_gain: Option<f64>,
    #[serde(default)]
    album_gain: Option<f64>,
    #[serde(default)]
    track_peak: Option<f64>,
    #[serde(default)]
    album_peak: Option<f64>,
}

struct Desktop {
    engine: AudioEngineHandle,
    db: Mutex<Connection>,
    root: PathBuf,
    waves: Arc<waves::Worker>,
    history: history::Recorder,
    companion: Arc<companion::Companion>,
    phase4: Mutex<phase4::Runtime>,
}

fn database(path: &Path) -> Result<Connection, String> {
    let db = Connection::open(path).map_err(|e| e.to_string())?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=3000;
        CREATE TABLE IF NOT EXISTS library(id TEXT PRIMARY KEY, path TEXT UNIQUE NOT NULL, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS workspace(id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL);")
        .map_err(|e| e.to_string())?;
    lyrics::schema(&db)?;
    profiles::schema(&db)?;
    Ok(db)
}

#[tauri::command]
async fn desktop_lyrics_get(key:String,app:tauri::AppHandle)->Result<Option<Value>,String>{tauri::async_runtime::spawn_blocking(move||{let state=app.state::<Desktop>();let db=state.db.lock().map_err(|e|e.to_string())?;lyrics::get(&db,&key)}).await.map_err(|e|e.to_string())?}
#[tauri::command]
async fn desktop_lyrics_save(key:String,record:Value,app:tauri::AppHandle)->Result<(),String>{tauri::async_runtime::spawn_blocking(move||{let state=app.state::<Desktop>();let db=state.db.lock().map_err(|e|e.to_string())?;lyrics::put(&db,&key,&record)}).await.map_err(|e|e.to_string())?}

#[tauri::command]
async fn desktop_track_context(id:String,app:tauri::AppHandle)->Result<Value,String>{
    tauri::async_runtime::spawn_blocking(move||{
        let state=app.state::<Desktop>();
        let track=lookup(&*state.db.lock().map_err(|e|e.to_string())?,&id)?.track;
        match track.source {
            TrackSource::Local{path}=>context::load(&id,&path,track.artwork_url.as_deref().map(Path::new),&state.db),
            _=>Ok(json!({"lyrics":null,"palette":null})),
        }
    }).await.map_err(|e|e.to_string())?
}

fn tracks(db: &Connection) -> Result<Vec<LibraryTrack>, String> {
    let mut stmt = db
        .prepare("SELECT data FROM library ORDER BY rowid")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.map(|r| serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string()))
        .collect()
}

#[tauri::command]
async fn desktop_boot(app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move||{
    let state=app.state::<Desktop>();
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let session = session::load(&db,&state.root)?;
    let library = tracks(&db)?;
    for t in &library {
        if let Some(art) = t.track.artwork_url.as_deref().map(Path::new) {
            ensure_thumb(&state.root, art);
        }
    }
    expose_covers(&app, &state.root, &library)?;
    for t in &library {
        register_gain(&state.engine, t);
    }
    queue_waveforms(&state.waves, &library);
    Ok(json!({ "tracks": library, "session": session }))
    }).await.map_err(|e|e.to_string())?
}

fn cached_cover_path(root: &Path, track: &LibraryTrack) -> Option<PathBuf> {
    let path = Path::new(track.track.artwork_url.as_deref()?);
    if path.parent()? != root.join("artwork") || path.file_name()? != format!("{}.webp", track.track.id).as_str() {
        return None;
    }
    path.canonicalize().ok()
}

/// 160px sibling of a cached cover; list rows decode far less than full-size art while scrolling.
fn thumb_path(root: &Path, artwork: &Path) -> Option<PathBuf> {
    if artwork.parent()? != root.join("artwork") {
        return None;
    }
    let mut name = artwork.file_stem()?.to_os_string();
    name.push(".thumb.webp");
    Some(artwork.with_file_name(name))
}

fn save_thumb(root: &Path, artwork: &Path, image: &image::DynamicImage) {
    if let Some(thumb) = thumb_path(root, artwork) {
        let _ = image
            .thumbnail(160, 160)
            .save_with_format(&thumb, image::ImageFormat::WebP);
    }
}

fn ensure_thumb(root: &Path, artwork: &Path) {
    let Some(thumb) = thumb_path(root, artwork) else {
        return;
    };
    if thumb.is_file() {
        return;
    }
    if let Ok(image) = image::open(artwork) {
        save_thumb(root, artwork, &image);
    }
}

fn expose_covers(app: &tauri::AppHandle, root: &Path, library: &[LibraryTrack]) -> Result<(), String> {
    let scope = app.asset_protocol_scope();
    for track in library {
        if let Some(path) = cached_cover_path(root, track) {
            // Windows can redirect individual cache files outside the directory's canonical path.
            scope.allow_file(path).map_err(|e| e.to_string())?;
        }
        if let Some(art) = track.track.artwork_url.as_deref().map(Path::new) {
            if let Some(thumb) = thumb_path(root, art).and_then(|p| p.canonicalize().ok()) {
                scope.allow_file(thumb).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn queue_waveforms(worker: &Arc<waves::Worker>, library: &[LibraryTrack]) {
    let jobs: Vec<_> = library.iter().filter_map(|t| match &t.track.source {
        TrackSource::Local { path } => Some((t.track.id.clone(), path.clone(), t.track.duration_ms)),
        _ => None,
    }).collect();
    let worker = worker.clone();
    // File probing stays off the IPC thread, including large library restores.
    let _ = std::thread::Builder::new().name("waveform-scan".into()).spawn(move || {
        for (id, path, duration) in jobs {
            if let Ok(job) = waves::Job::new(id, path, duration) { worker.request(job, false); }
        }
    });
}

fn queue_tracks(db: &Connection, ids: &[String]) -> Result<Vec<QueueTrack>, String> {
    if ids.len() <= 32 { return ids.iter().map(|id| lookup(db, id).map(|t| t.track)).collect(); }
    let library: std::collections::HashMap<_, _> = tracks(db)?.into_iter().map(|t| (t.track.id.clone(), t.track)).collect();
    ids.iter().map(|id| library.get(id).cloned().ok_or_else(|| "Track is no longer in the library".into())).collect()
}

#[tauri::command]
async fn desktop_save(session: Value, app:tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move||{
    let state=app.state::<Desktop>();
    let db = state.db.lock().map_err(|e| e.to_string())?;
    session::save(&db,&state.root,&session)?;
    drop(db);
    // Use the engine's actual audio settings, including changes from a paired phone.
    phase4::snapshot(&state);
    Ok(())
    }).await.map_err(|e|e.to_string())?
}

fn lookup(db: &Connection, id: &str) -> Result<LibraryTrack, String> {
    let data: String = db
        .query_row("SELECT data FROM library WHERE id=?1", [id], |r| r.get(0))
        .map_err(|_| "Track is no longer in the library".to_string())?;
    serde_json::from_str(&data).map_err(|e| e.to_string())
}

#[tauri::command]
async fn desktop_control(action: String, value: Value, app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move||{
    let state=app.state::<Desktop>();
    let e = &state.engine;
    let result = match action.as_str() {
        "play" => e.play(),
        "pause" => e.pause(),
        "stop" => e.stop(),
        "toggle" => e.toggle().map(|_| ()),
        "next" => e.next(),
        "previous" => e.prev(),
        "seek" => e.seek(value.as_u64().ok_or("Invalid position")?),
        "loop" => e.set_loop(serde_json::from_value(value).map_err(|_| "Invalid loop selection")?),
        "volume" => {
            let v = value
                .as_f64()
                .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                .ok_or("Invalid volume")?;
            e.set_volume(v as f32)
        }
        "shuffle" => e
            .set_shuffle(value.as_bool().ok_or("Invalid shuffle state")?)
            .map(|_| ()),
        "repeat" => e
            .set_repeat(serde_json::from_value(value).map_err(|_| "Invalid repeat mode")?)
            .map(|_| ()),
        _ => return Err("Unknown playback action".into()),
    };
    result.map_err(|e| e.to_string())?;
    Ok(())
    }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn desktop_queue(
    ids: Vec<String>,
    current: usize,
    position: u64,
    playing: bool,
    playlist: Option<String>,
    restore_sound: Option<bool>,
    shuffle: Option<bool>,
    repeat: Option<crate::RepeatMode>,
    edit: Option<bool>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move||{
    let state=app.state::<Desktop>();
    if ids.len() > 100_000 || (!ids.is_empty() && current >= ids.len()) {
        return Err("Invalid queue selection".into());
    }
    let list = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        queue_tracks(&db, &ids)?
    };
    let playlist=playlist.unwrap_or_default();
    if playlist.len()>128{return Err("Invalid playlist context".into());}
    let selected_album=list.get(current).map(|t|format!("{}\0{}",t.artist,t.album)).unwrap_or_default();
    let mut runtime=state.phase4.lock().map_err(|e|e.to_string())?;
    if edit.unwrap_or(false) {
        if state.engine.current_track().as_ref().map(|t| &t.id) != list.get(current).map(|t| &t.id) {
            return Err("Playing track changed; retry the queue edit".into());
        }
        let flags=state.engine.get_queue();
        state.engine.load_queue_restored(list,current,flags.is_shuffled,flags.repeat_mode).map_err(|e|e.to_string())?;
        runtime.playlist=playlist;
        return Ok(());
    }
    state.engine.pause().map_err(|e| e.to_string())?;
    if restore_sound.unwrap_or(false){state.engine.load_queue_restored(list,current,shuffle.unwrap_or(false),repeat.unwrap_or_default()).map_err(|e|e.to_string())?;}
    else{state.engine.load_queue(list,current).map_err(|e|e.to_string())?;}
    state.engine.seek(position).map_err(|e| e.to_string())?;
    runtime.playlist=playlist;
    if restore_sound.unwrap_or(false){runtime.context=Some((selected_album,runtime.playlist.clone(),state.engine.output_device_name().to_string()));runtime.base=None;}
    else{runtime.context=None;}
    drop(runtime);
    if playing {
        state.engine.play().map_err(|e| e.to_string())?;
    }
    Ok(())
    }).await.map_err(|e|e.to_string())?
}

fn import_one(path: &Path, root: &Path, db: &Connection) -> Result<LibraryTrack, String> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !path.is_file() || !["flac", "mp3", "wav"].contains(&ext.as_str()) {
        return Err("Choose a FLAC, MP3, or WAV file".into());
    }
    let path_string = path.to_string_lossy().to_string();
    let id: String = db
        .query_row(
            "SELECT id FROM library WHERE path=?1",
            [&path_string],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| uuid::Uuid::new_v4().to_string());
    let file = lofty::read_from_path(&path).map_err(|e| e.to_string())?;
    let props = file.properties();
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let title = tag
        .and_then(|t| t.title())
        .map(|s| s.into_owned())
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        });
    let artist = tag
        .and_then(|t| t.artist())
        .map(|s| s.into_owned())
        .unwrap_or_else(|| "Unknown artist".into());
    let album = tag
        .and_then(|t| t.album())
        .map(|s| s.into_owned())
        .unwrap_or_else(|| "Local collection".into());
    let artwork_url = tag.and_then(|t| t.pictures().first()).and_then(|pic| {
        let image = image::ImageReader::new(std::io::Cursor::new(pic.data()))
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?;
        let out = root.join("artwork").join(format!("{id}.webp"));
        image
            .thumbnail(640, 640)
            .save_with_format(&out, image::ImageFormat::WebP)
            .ok()?;
        save_thumb(root, &out, &image);
        Some(out.to_string_lossy().to_string())
    });
    let number = |key: ItemKey, gain: bool| {
        tag.and_then(|t| t.get_string(&key))
            .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
            .filter(|v| {
                v.is_finite()
                    && if gain {
                        (-60.0..=24.0).contains(v)
                    } else {
                        (0.0..=100.0).contains(v)
                    }
            })
    };
    let track = LibraryTrack {
        track: QueueTrack {
            id,
            title,
            artist,
            album,
            duration_ms: props.duration().as_millis() as u64,
            artwork_url,
            source: TrackSource::Local { path: path.clone() },
        },
        codec: ext.to_uppercase(),
        sample_rate: props.sample_rate().unwrap_or(0),
        bit_depth: props.bit_depth().unwrap_or(0),
        bitrate: props.audio_bitrate().unwrap_or(0),
        file_size: std::fs::metadata(&path).map_err(|e| e.to_string())?.len(),
        track_gain: number(ItemKey::ReplayGainTrackGain, true),
        album_gain: number(ItemKey::ReplayGainAlbumGain, true),
        track_peak: number(ItemKey::ReplayGainTrackPeak, false),
        album_peak: number(ItemKey::ReplayGainAlbumPeak, false),
    };
    let data = serde_json::to_string(&track).map_err(|e| e.to_string())?;
    db.execute("INSERT INTO library(id,path,data) VALUES(?1,?2,?3) ON CONFLICT(path) DO UPDATE SET data=excluded.data", params![track.track.id, path_string, data]).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(
        root.join("waveforms")
            .join(format!("{}.json", track.track.id)),
    );
    Ok(track)
}

#[tauri::command]
async fn desktop_import(paths: Vec<PathBuf>, app: tauri::AppHandle) -> Result<Value, String> {
    if paths.len() > 10_000 {
        return Err("Import at most 10,000 files at a time".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (paths,mut errors)=import::collect(paths)?;
        let state = app.state::<Desktop>();
        let mut imported = Vec::new();
        for path in paths {
            // Release the library lock between files so a folder import cannot block transport lookups for the entire batch.
            let result=(||{
                let mut db=state.db.lock().map_err(|e|e.to_string())?;
                let tx=db.transaction().map_err(|e|e.to_string())?;
                let track=import_one(&path,&state.root,&tx)?;
                tx.commit().map_err(|e|e.to_string())?;
                Ok::<_,String>(track)
            })();
            match result {
                Ok(track) => {
                    register_gain(&state.engine, &track);
                    imported.push(track);
                }
                Err(e) => errors.push(format!(
                    "{}: {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }
        }
        expose_covers(&app, &state.root, &imported)?;
        queue_waveforms(&state.waves, &imported);
        Ok(json!({ "tracks": imported, "errors": errors }))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn register_gain(engine: &AudioEngineHandle, t: &LibraryTrack) {
    engine.processing.register(
        t.track.id.clone(),
        crate::audio::processing::ReplayGain {
            track: t.track_gain,
            album: t.album_gain,
            track_peak: t.track_peak,
            album_peak: t.album_peak,
        },
    );
}
#[tauri::command]
fn desktop_processing(
    settings: crate::audio::processing::Settings,
    state: State<'_, Desktop>,
) -> Result<(), String> {
    phase4::processing(&state,settings)
}

fn edit_one(
    id: &str,
    patch: &MetadataPatch,
    cover: Option<&Path>,
    write_files: bool,
    state: &Desktop,
) -> Result<LibraryTrack, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let mut track = lookup(&db, id)?;
    let TrackSource::Local { path } = &track.track.source else {
        return Err("Only imported local files can be edited".into());
    };
    let path = path.clone();
    let picture = if let Some(cover) = cover {
        if std::fs::metadata(cover).map_err(|e| e.to_string())?.len() > 20_000_000 {
            return Err("Cover artwork must be smaller than 20 MB".into());
        }
        let image = image::open(cover).map_err(|e| e.to_string())?;
        let mut data = std::io::Cursor::new(Vec::new());
        image
            .thumbnail(640, 640)
            .write_to(&mut data, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Some(data.into_inner())
    } else {
        None
    };
    let backup = if write_files {
        Some(tags::write_tags(
            &path,
            patch,
            picture.as_deref(),
            &state.root,
        )?)
    } else {
        None
    };
    if let Some(v) = &patch.title {
        track.track.title = v.clone();
    }
    if let Some(v) = &patch.artist {
        track.track.artist = v.clone();
    }
    if let Some(v) = &patch.album {
        track.track.album = v.clone();
    }
    if let Some(data) = picture {
        let artwork =
            state
                .root
                .join("artwork")
                .join(format!("{}-{}.png", id, uuid::Uuid::new_v4()));
        if let Err(e) = std::fs::write(&artwork, data) {
            if let Some(saved) = &backup {
                let _ = std::fs::copy(saved, &path);
            }
            return Err(e.to_string());
        }
        if let Ok(image) = image::open(&artwork) {
            save_thumb(&state.root, &artwork, &image);
        }
        track.track.artwork_url = Some(artwork.to_string_lossy().to_string());
    }
    track.file_size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    let data = serde_json::to_string(&track).map_err(|e| e.to_string())?;
    if let Err(e) = db.execute("UPDATE library SET data=?1 WHERE id=?2", params![data, id]) {
        if let Some(saved) = &backup {
            let _ = std::fs::copy(saved, &path);
        }
        return Err(e.to_string());
    }
    Ok(track)
}
#[tauri::command]
async fn desktop_metadata(
    ids: Vec<String>,
    patch: MetadataPatch,
    artwork_path: Option<PathBuf>,
    write_files: bool,
    app: tauri::AppHandle,
) -> Result<Value, String> {
    if ids.is_empty() || ids.len() > 10000 {
        return Err("Select between 1 and 10,000 tracks".into());
    }
    patch.validate()?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        let mut updated = Vec::new();
        let mut errors = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            match edit_one(&id, &patch, artwork_path.as_deref(), write_files, &state) {
                Ok(t) => updated.push(t),
                Err(e) => errors.push(format!("{id}: {e}")),
            }
        }
        expose_covers(&app, &state.root, &updated)?;
        if write_files { queue_waveforms(&state.waves, &updated); }
        Ok(json!({"tracks":updated,"errors":errors}))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn desktop_wave(id: String, app:tauri::AppHandle) -> Result<waves::Reply, String> {
    tauri::async_runtime::spawn_blocking(move||{
    let state=app.state::<Desktop>();
    let track = lookup(&*state.db.lock().map_err(|e| e.to_string())?, &id)?.track;
    match track.source {
        TrackSource::Local { path } => Ok(state.waves.request(waves::Job::new(id, path, track.duration_ms)?, true)),
        _ => Ok(waves::Reply { id: id.clone(), key: id, peaks: Some(Vec::new()) }),
    }
    }).await.map_err(|e|e.to_string())?
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(compact::Compact::default())
        .manage(capsules::Jobs::default())
        
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            std::fs::create_dir_all(root.join("artwork"))?;
            std::fs::create_dir_all(root.join("waveforms"))?;
            let db = database(&root.join("tracksy.sqlite3"))?;
            let engine = AudioEngineHandle::new();
            let history=history::Recorder::start(root.join("tracksy.sqlite3"))?;
            let phone_handle=app.handle().clone();
            let companion=Arc::new(companion::Companion::new(Arc::new(move|control|phase4::phone(&phone_handle,control))));
            #[cfg(windows)]
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(hwnd) = window.hwnd() {
                    if let Ok(mut smtc) = engine.smtc.lock() {
                        smtc.attach_hwnd(hwnd.0 as isize);
                    }
                }
            }
            let events = engine.receiver().clone();
            let relay_engine = engine.clone();
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("desktop-events".into())
                .spawn(move || {
                    let mut heartbeat = Instant::now();
                    let mut energy_tick = Instant::now();
                    let mut clock_tick = Instant::now();
                    let mut last_clock = None;
                    let mut last_energy = None;
                    loop {
                        match events.recv_timeout(Duration::from_millis(16)) {
                            Ok(AudioEvent::StateChanged(p)) => {
                                let _ = handle.emit("tracksy://playback-state", p);
                                emit_clock(&handle,&relay_engine,"transport", &mut last_clock);
                            }
                            Ok(AudioEvent::QueueUpdated(q)) => {
                                let _ = handle.emit("tracksy://queue-updated", q);
                                if let Some(state)=handle.try_state::<Desktop>(){phase4::snapshot(&state);}
                            }
                            Ok(AudioEvent::TrackChanged(_)) => {
                                let _ = handle
                                    .emit("tracksy://queue-updated", relay_engine.get_queue());
                                if let Some(state)=handle.try_state::<Desktop>(){phase4::snapshot(&state);}
                            }
                            Ok(AudioEvent::Error(e)) => {
                                let _ = handle.emit("tracksy://error", e.to_string());
                            }
                            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                        }
                        if heartbeat.elapsed() >= Duration::from_secs(2) {
                            let _ =
                                handle.emit("tracksy://playback-state", relay_engine.get_state());
                            heartbeat = Instant::now();

                        }
                        if clock_tick.elapsed() >= Duration::from_millis(100) {
                            phase4::tick(&handle);
                            emit_clock(&handle,&relay_engine,"heartbeat", &mut last_clock);
                            clock_tick = Instant::now();
                        }
                        if energy_tick.elapsed() >= Duration::from_millis(16) {
                            let energy = relay_engine.energy.snapshot();
                            let signature = (energy.energy.to_bits(), energy.available);
                            // Only speak when the level moves, so a paused app sends no 60 Hz IPC.
                            if last_energy != Some(signature) {
                                last_energy = Some(signature);
                                let _ = handle.emit("tracksy://fft-energy", energy);
                            }
                            energy_tick = Instant::now();
                        }
                    }
                })?;
            let wave_handle = app.handle().clone();
            let waves = waves::Worker::new(root.join("waveforms"), move |ready| { let _ = wave_handle.emit("tracksy://waveform-ready", ready); });
            app.manage(Desktop {
                engine,
                db: Mutex::new(db),
                root,
                waves,
                history, companion, phase4:Mutex::new(phase4::Runtime::default()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_boot,
            desktop_save,
            desktop_control,
            desktop_queue,
            desktop_import,
            desktop_wave,
            desktop_processing,
            desktop_metadata,
            desktop_lyrics_get,
            desktop_lyrics_save,
            desktop_track_context,
            phase4::desktop_mix,phase4::desktop_history,phase4::desktop_history_session,phase4::desktop_history_artist,phase4::desktop_history_flush,
            phase4::desktop_profiles,phase4::desktop_profile_save,phase4::desktop_profile_bind,phase4::desktop_profile_delete,
            phase4::desktop_pocket,phase4::desktop_pocket_lyrics,compact::desktop_compact,compact::desktop_fullscreen,
            capsules::desktop_capsule_read,capsules::desktop_capsule_write,capsules::desktop_capsule_hash,capsules::desktop_capsule_cancel
        ])
        .run(tauri::generate_context!())
        .expect("Tracksy desktop could not start");
}

fn emit_clock(handle:&tauri::AppHandle,engine:&AudioEngineHandle,event_type:&str,last:&mut Option<(Option<String>,u64)>){
    let (p,id,ready)=engine.timing_state();
    let consumed=engine.listening_sample().consumed_frames;
    let advancing=ready && p.status==crate::AudioPlaybackStatus::Playing && last.as_ref().is_some_and(|(prior,frames)|prior==&id && consumed>*frames);
    *last=Some((id.clone(),consumed));
    let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    let _=handle.emit("tracksy://timing-clock",json!({"status":p.status,"position_ms":p.position_ms,"duration_ms":p.duration_ms,"volume":p.volume,"system_time_ms":now,"event_type":event_type,"track_id":id,"advancing":advancing,"phrase_loop":engine.phrase_loop()}));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_import_preserves_identity_and_caches_real_webp_artwork() {
        let root = std::env::temp_dir().join(format!("tracksy-import-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("artwork")).unwrap();
        let path = root.join("local.wav");
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav"),&path).unwrap();
        let mut picture = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(16,16,image::Rgba([255,158,128,255])))
            .write_to(&mut picture,image::ImageFormat::Png).unwrap();
        tags::write_tags(&path,&MetadataPatch {title:Some("Phase 2 local track".into()),artist:Some("Tracksy test".into()),album:Some("Local verification".into())},Some(picture.get_ref()),&root).unwrap();
        let db = database(&root.join("test.sqlite3")).unwrap();
        let first = import_one(&path,&root,&db).unwrap();
        let again = import_one(&path,&root,&db).unwrap();
        assert_eq!(first.track.id,again.track.id);
        assert_eq!(tracks(&db).unwrap().len(),1);
        assert_eq!(first.track.title,"Phase 2 local track");
        assert_eq!(first.codec,"WAV");
        assert!(first.track.duration_ms>0 && first.sample_rate>0);
        let artwork = PathBuf::from(first.track.artwork_url.as_ref().unwrap());
        assert!(artwork.starts_with(root.join("artwork")));
        assert_eq!(image::guess_format(&std::fs::read(&artwork).unwrap()).unwrap(),image::ImageFormat::WebP);
        let thumb = thumb_path(&root, &artwork).unwrap();
        assert!(thumb.is_file());
        assert_eq!(image::guess_format(&std::fs::read(&thumb).unwrap()).unwrap(),image::ImageFormat::WebP);
        assert_eq!(cached_cover_path(&root, &first), Some(artwork.canonicalize().unwrap()));
        let mut invalid = first.clone();
        invalid.track.artwork_url = Some(path.to_string_lossy().into_owned());
        assert!(cached_cover_path(&root, &invalid).is_none());
        invalid.track.artwork_url = Some(root.join("artwork").join("wrong-id.webp").to_string_lossy().into_owned());
        assert!(cached_cover_path(&root, &invalid).is_none());
        invalid.track.artwork_url = Some(root.join("artwork").join("..").join(format!("{}.webp", first.track.id)).to_string_lossy().into_owned());
        assert!(cached_cover_path(&root, &invalid).is_none());
        assert!(import_one(&root.join("missing.wav"),&root,&db).is_err());
        drop(db); std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn database_session_roundtrip_and_schema_are_idempotent() {
        let db = database(Path::new(":memory:")).unwrap();
        db.execute("INSERT INTO workspace VALUES(1,?1)", ["{\"version\":1}"])
            .unwrap();
        assert!(tracks(&db).unwrap().is_empty());
        assert!(lookup(&db, "missing").is_err());
        let saved: String = db
            .query_row("SELECT data FROM workspace", [], |r| r.get(0))
            .unwrap();
        assert_eq!(saved, "{\"version\":1}");
    }
    #[test]
    fn large_queue_lookup_preserves_order_duplicates_and_missing_errors() {
        let root = std::env::temp_dir().join(format!("tracksy-queue-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("artwork")).unwrap();
        let db=database(Path::new(":memory:")).unwrap();
        let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav");
        let track=import_one(&path,&root,&db).unwrap();
        let ids=vec![track.track.id.clone();64];
        assert_eq!(queue_tracks(&db,&ids).unwrap().len(),64);
        assert!(queue_tracks(&db,&["missing".into()]).is_err());
        let mut bad=ids;bad.push("missing".into());assert!(queue_tracks(&db,&bad).is_err());
        drop(db);std::fs::remove_dir_all(root).unwrap();
    }
}
