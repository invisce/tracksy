use crate::audio::AudioError;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};
#[derive(Clone)]
pub struct Prepared {
    pub samples: super::deck::Pcm,
    pub duration_ms: u64,
}
type Slot = Arc<OnceLock<Result<Prepared, AudioError>>>;
struct Entry {
    path: PathBuf,
    key: String,
    slot: Slot,
}
#[derive(Default)]
struct State {
    entries: Vec<Entry>,
    job: Option<(PathBuf, Slot, u64)>,
    running: bool,
}
#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
}
pub fn file_key(path: &Path) -> Result<String, AudioError> {
    let m = path
        .metadata()
        .map_err(|e| AudioError::DecoderError(e.to_string()))?;
    let time = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|t| t.as_nanos())
        .unwrap_or(0);
    Ok(format!("{}:{}:{time}", path.to_string_lossy(), m.len()))
}
fn decode(path:&Path,duration_ms:u64)->Result<Prepared,AudioError>{
    let samples=super::deck::Pcm::open(path,0,duration_ms)?;
    let duration_ms=samples.duration_ms().unwrap_or(0);
    Ok(Prepared{samples,duration_ms})
}
impl Shared {
    pub fn release(&self,path:&Path){self.state.lock().unwrap_or_else(|e|e.into_inner()).entries.retain(|e|e.path!=path);}
    pub fn ready(&self, path: &Path) -> Option<Prepared> {
        // File fingerprints are checked at prefetch/load, never in the steady audio refill loop.
        let state = self.state.lock().ok()?;
        let entry = state.entries.iter().find(|entry| entry.path == path)?;
        entry.slot.get()?.as_ref().ok().cloned()
    }
    fn slot(&self, path: &Path, key: &str) -> Slot {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = state.entries.iter().find(|entry| entry.key == key) { return entry.slot.clone(); }
        state.entries.retain(|entry| entry.path != path);
        let slot = Arc::new(OnceLock::new());
        if state.entries.len() == 2 { state.entries.remove(0); }
        state.entries.push(Entry {
            path: path.into(),
            key: key.into(),
            slot: slot.clone(),
        });
        slot
    }
    pub fn load(&self, path: &Path, duration_ms:u64) -> Result<Prepared, AudioError> {
        let key = file_key(path)?;
        let slot = self.slot(path,&key);
        let result = slot.get_or_init(|| decode(path,duration_ms)).clone();
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        // Playback takes ownership of this worker; the next occurrence gets an independent decoder.
        state.entries.retain(|e| !Arc::ptr_eq(&e.slot,&slot));
        result
    }
    pub fn prefetch(self: &Arc<Self>, path: &Path, duration_ms: u64) {
        let Ok(key) = file_key(path) else {
            return;
        };
        let slot = self.slot(path,&key);
        if slot.get().is_some() {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.job = Some((path.into(), slot,duration_ms));
        if state.running {
            return;
        }
        state.running = true;
        drop(state);
        let shared = self.clone();
        if std::thread::Builder::new()
            .name("audio-lookahead".into())
            .spawn(move || loop {
                let job = {
                    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    match state.job.take() {
                        Some(job) => job,
                        None => {
                            state.running = false;
                            break;
                        }
                    }
                };
                let (path, slot,duration_ms) = job;
                let result = slot.get_or_init(|| decode(&path,duration_ms));
                if result.is_err() {
                    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    if state.entries.iter().any(|e| Arc::ptr_eq(&e.slot, &slot))
                    {
                        state.entries.retain(|e| !Arc::ptr_eq(&e.slot, &slot));
                    }
                }
            })
            .is_err()
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            s.running = false;
            s.job = None;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refill_cache_lookups_and_release_need_no_filesystem_access() {
        let shared=Shared::default();let path=Path::new("tracksy-file-is-not-on-disk.wav");
        let slot=shared.slot(path,"already-fingerprinted");
        slot.set(Ok(Prepared{samples:super::super::deck::Pcm::memory(vec![0.25;480]),duration_ms:5})).ok().unwrap();
        assert!(shared.ready(path).is_some());
        shared.release(path);assert!(shared.ready(path).is_none());
    }
    #[test]
    fn transient_decode_failure_does_not_poison_the_cached_track(){
        let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav");
        let shared=Shared::default();let slot=shared.slot(&path,&file_key(&path).unwrap());
        slot.set(Err(AudioError::DecoderError("temporary read failure".into()))).ok().unwrap();
        assert!(shared.load(&path,0).is_err());assert!(shared.load(&path,0).is_ok());
    }
    #[test]
    fn retains_two_decode_slots_and_evicts_the_oldest(){
        let shared=Shared::default();let first=shared.slot(Path::new("outgoing"),"outgoing");let next=shared.slot(Path::new("incoming"),"incoming");
        assert!(Arc::ptr_eq(&first,&shared.slot(Path::new("outgoing"),"outgoing")));assert!(Arc::ptr_eq(&next,&shared.slot(Path::new("incoming"),"incoming")));
        shared.slot(Path::new("third"),"third");assert_eq!(shared.state.lock().unwrap().entries.len(),2);
        assert!(!Arc::ptr_eq(&first,&shared.slot(Path::new("outgoing"),"outgoing")));
    }
    #[test]
    fn background_lookahead_reuses_the_same_decode_on_play() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav");
        let shared = Arc::new(Shared::default());
        shared.prefetch(&path, 1000);
        let slot = shared.slot(&path,&file_key(&path).unwrap());
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while slot.get().is_none() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let prepared = slot
            .get()
            .expect("background decode completed")
            .as_ref()
            .unwrap();
        let playback = shared.load(&path,0).unwrap();
        assert!(prepared.samples.shares_worker(&playback.samples));
        let oversized = Arc::new(Shared::default());
        oversized.prefetch(&path, 1_000_000);
        assert!(!oversized.state.lock().unwrap().entries.is_empty());
    }
    #[test]
    fn playback_has_an_independent_cursor_and_new_file_metadata_invalidates_the_key() {
        let path =
            std::env::temp_dir().join(format!("tracksy-preload-{}.wav", uuid::Uuid::new_v4()));
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav"),
            &path,
        )
        .unwrap();
        let s = Shared::default();
        let a = s.load(&path,0).unwrap();
        let b = s.load(&path,0).unwrap();
        assert!(!a.samples.shares_worker(&b.samples));
        let before = file_key(&path).unwrap();
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(&[0])
            .unwrap();
        assert_ne!(before, file_key(&path).unwrap());
        std::fs::remove_file(path).unwrap();
    }
}
