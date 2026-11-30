use super::{companion, history, profiles, Desktop};
use crate::audio::{mix, processing};
use serde_json::{json, Value};
use tauri::{Emitter, Manager, State};

#[derive(Default)]
pub struct Runtime {
    pub playlist: String,
    pub context: Option<(String, String, String)>,
    pub base: Option<(processing::Settings, mix::Settings)>,
    pub lyrics_id: String,
    pub lyrics: Vec<companion::Line>,
    pub xy: [f32; 2],
    pub phone_sample: Option<(Option<String>, u64, u64)>,
}
pub fn snapshot(state: &Desktop) {
    let runtime = state.phase4.lock().unwrap_or_else(|e| e.into_inner());
    let q = state.engine.get_queue();
    let p = state.engine.get_state();
    let value = json!({"version":1,"queue":q.tracks.iter().map(|t|&t.id).collect::<Vec<_>>(),"current":q.current_index,"position":p.position_ms,"volume":p.volume,"shuffle":q.is_shuffled,"repeat":q.repeat_mode,"processing":state.engine.processing.settings(),"mix":state.engine.mix.get(),"activeCrate":runtime.playlist});
    drop(runtime);
    if let Err(e) = state.history.snapshot(&value) {
        eprintln!("Listening snapshot: {e}");
    }
}
pub fn processing(state: &Desktop, settings: processing::Settings) -> Result<(), String> {
    let mut runtime = state.phase4.lock().map_err(|e| e.to_string())?;
    state.engine.processing.configure(settings.clone())?;
    runtime.xy = profiles::coordinates(&settings.gains);
    if let Some((base, _)) = &mut runtime.base {
        *base = settings;
    }
    Ok(())
}
pub fn tick(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<Desktop>() else {
        return;
    };
    let mut runtime = state.phase4.lock().unwrap_or_else(|e| e.into_inner());
    let sample = state.engine.listening_sample();
    let track = state.engine.current_track();
    let (p, _, ready) = state.engine.timing_state();
    let advancing = runtime
        .phone_sample
        .as_ref()
        .is_some_and(|(id, generation, frames)| {
            id == &sample.track_id
                && *generation == sample.generation
                && sample.consumed_frames > *frames
        });
    runtime.phone_sample = Some((
        sample.track_id.clone(),
        sample.generation,
        sample.consumed_frames,
    ));
    let device = state.engine.output_device_name().to_string();
    if device != "Headless output" {
        state.history.observe(history::Observation {
            sample,
            track: track.as_ref().map(history::TrackInfo::from),
            position_ms: p.position_ms,
            now_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
        });
    }
    let album = track
        .as_ref()
        .map(|t| format!("{}\0{}", t.artist, t.album))
        .unwrap_or_default();
    let context = (album, runtime.playlist.clone(), device);
    if runtime.context.as_ref() != Some(&context) {
        // Library imports can own this connection for a whole batch; retry on the next tick.
        if let Ok(db) = state.db.try_lock() {
            let profile = profiles::resolve(&db, &context.0, &context.1, &context.2);
            drop(db);
            let result = (|| -> Result<(), String> {
                let profile = profile?;
                if let Some(profile) = profile {
                    profile.processing.validate()?;
                    profile.mix.validate()?;
                    if runtime.base.is_none() {
                        runtime.base =
                            Some((state.engine.processing.settings(), state.engine.mix.get()));
                    }
                    state
                        .engine
                        .processing
                        .configure(profile.processing.clone())?;
                    state.engine.mix.configure(profile.mix.clone())?;
                    runtime.xy = profiles::coordinates(&profile.processing.gains);
                    app.emit("tracksy://sound-changed",json!({"processing":profile.processing,"mix":profile.mix,"name":profile.name})).map_err(|e|e.to_string())?;
                } else if let Some((processing, mix)) = runtime.base.take() {
                    state.engine.processing.configure(processing.clone())?;
                    state.engine.mix.configure(mix.clone())?;
                    runtime.xy = profiles::coordinates(&processing.gains);
                    let _ = app.emit(
                        "tracksy://sound-changed",
                        json!({"processing":processing,"mix":mix}),
                    );
                }
                Ok(())
            })();
            if let Err(e) = result {
                let _ = app.emit("tracksy://error", format!("Sound profile: {e}"));
            }
            runtime.context = Some(context);
        }
    }
    if state.companion.status().running {
        let id = track.as_ref().map(|t| t.id.as_str()).unwrap_or("");
        state.companion.publish(companion::Snapshot {
            title: track.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
            artist: track.as_ref().map(|t| t.artist.clone()).unwrap_or_default(),
            playing: p.status == crate::AudioPlaybackStatus::Playing && ready && advancing,
            position_ms: p.position_ms,
            duration_ms: p.duration_ms,
            phrase_loop: state.engine.phrase_loop().map(|p| [p.start_ms, p.end_ms]),
            energy: state.engine.energy.snapshot().energy,
            lyrics: if runtime.lyrics_id == id {
                runtime.lyrics.clone()
            } else {
                Vec::new()
            },
            xy: runtime.xy,
        });
    }
}
pub fn phone(app: &tauri::AppHandle, control: companion::Control) -> Result<(), String> {
    let state = app.state::<Desktop>();
    let e = &state.engine;
    use companion::Control::*;
    match control {
        Play => e.play().map_err(|e| e.to_string()),
        Pause => e.pause().map_err(|e| e.to_string()),
        Next | Prev => {
            let result = if matches!(control, Next) {
                e.next()
            } else {
                e.prev()
            };
            result.map_err(|e| e.to_string())?;
            Ok(())
        }
        Seek { position_ms } => e
            .seek(position_ms.min(e.get_state().duration_ms))
            .map_err(|e| e.to_string()),
        Xy { x, y } => {
            let mut settings = e.processing.settings();
            settings.gains = profiles::radar(x as f64, y as f64)?;
            settings.enabled = true;
            processing(&state, settings.clone())?;
            state.phase4.lock().map_err(|e| e.to_string())?.xy = [x, y];
            app.emit(
                "tracksy://sound-changed",
                json!({"processing":settings,"mix":e.mix.get()}),
            )
            .map_err(|e| e.to_string())
        }
    }
}
#[tauri::command]
pub fn desktop_mix(settings: mix::Settings, state: State<'_, Desktop>) -> Result<(), String> {
    let mut runtime = state.phase4.lock().map_err(|e| e.to_string())?;
    state.engine.mix.configure(settings.clone())?;
    if let Some((_, base)) = &mut runtime.base {
        *base = settings;
    }
    Ok(())
}
#[tauri::command]
pub async fn desktop_history(app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Desktop>().history.summary())
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn desktop_history_session(id: String, app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Desktop>().history.session(&id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn desktop_history_artist(artist: String, after: Option<history::ArtistCursor>, app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Desktop>().history.artist(artist, after))
        .await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn desktop_history_flush(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        state.engine.pause().map_err(|e| e.to_string())?;
        snapshot(&state);
        let observation = (state.engine.output_device_name() != "Headless output").then(|| {
            history::Observation {
                sample: state.engine.listening_sample(),
                track: state
                    .engine
                    .current_track()
                    .as_ref()
                    .map(history::TrackInfo::from),
                position_ms: state.engine.get_state().position_ms,
                now_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
            }
        });
        state.history.flush(observation)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn desktop_profiles(app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move||{
        let state=app.state::<Desktop>();
        let db=state.db.lock().map_err(|e|e.to_string())?;
        Ok(json!({"profiles":profiles::list(&db)?,"bindings":profiles::bindings(&db)?,"device":state.engine.output_device_name()}))
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn desktop_profile_save(
    profile: profiles::Profile,
    app: tauri::AppHandle,
) -> Result<profiles::Profile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        let profile = profiles::save(&*state.db.lock().map_err(|e| e.to_string())?, profile)?;
        state.phase4.lock().map_err(|e| e.to_string())?.context = None;
        Ok(profile)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn desktop_profile_bind(
    binding: profiles::Binding,
    app: tauri::AppHandle,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        profiles::bind(&*state.db.lock().map_err(|e| e.to_string())?, binding)?;
        state.phase4.lock().map_err(|e| e.to_string())?.context = None;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn desktop_profile_delete(id: String, app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        profiles::remove(&mut *state.db.lock().map_err(|e| e.to_string())?, &id)?;
        state.phase4.lock().map_err(|e| e.to_string())?.context = None;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn desktop_pocket(
    action: String,
    app: tauri::AppHandle,
) -> Result<companion::Status, String> {
    let companion = app.state::<Desktop>().companion.clone();
    match action.as_str() {
        "start" => companion.start().await,
        "stop" => Ok(companion.stop()),
        "status" => Ok(companion.status()),
        _ => Err("Unknown phone action".into()),
    }
}
#[tauri::command]
pub fn desktop_pocket_lyrics(
    id: String,
    lines: Vec<companion::Line>,
    state: State<'_, Desktop>,
) -> Result<(), String> {
    if id.len() > 128
        || lines.len() > 10000
        || lines.iter().map(|l| l.text.len()).sum::<usize>() > 500_000
    {
        return Err("Lyrics exceed the sharing limit".into());
    }
    let mut runtime = state.phase4.lock().map_err(|e| e.to_string())?;
    runtime.lyrics_id = id;
    runtime.lyrics = lines;
    Ok(())
}
