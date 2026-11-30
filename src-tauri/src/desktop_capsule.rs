use rusqlite::{Connection,OptionalExtension};
use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{collections::{HashMap,HashSet,VecDeque},fs::{self,File,OpenOptions},io::{Read,Write},path::Path,sync::{atomic::{AtomicBool,Ordering},Arc,Mutex},time::{Duration,Instant}};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

const LIMIT:u64=2_000_000;
#[derive(Default)]
struct State {active:Option<(String,Arc<AtomicBool>)>,cancelled:VecDeque<String>}
#[derive(Default)]
pub struct Jobs(Mutex<State>);
struct Job<'a>{owner:&'a Jobs,token:String,cancel:Arc<AtomicBool>}
fn token(value:&str)->Result<(),String>{if value.is_empty()||value.len()>64||!value.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'){return Err("Invalid fingerprint request".into());}Ok(())}
impl Jobs {
    fn start(&self,value:String)->Result<Job<'_>,String>{
        token(&value)?;
        let mut state=self.0.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(i)=state.cancelled.iter().position(|t|t==&value){state.cancelled.remove(i);return Err("Cancelled".into());}
        if state.active.is_some(){return Err("Another fingerprint request is still finishing".into());}
        let cancel=Arc::new(AtomicBool::new(false));state.active=Some((value.clone(),cancel.clone()));
        Ok(Job{owner:self,token:value,cancel})
    }
    fn cancel(&self,value:String){
        let mut state=self.0.lock().unwrap_or_else(|e|e.into_inner());
        if let Some((active,cancel))=&state.active {if active==&value{cancel.store(true,Ordering::Release);return;}}
        // Cancellation can arrive before the async hash handler starts; retain bounded tombstones.
        if !state.cancelled.contains(&value){if state.cancelled.len()==32{state.cancelled.pop_front();}state.cancelled.push_back(value);}
    }
}
impl Drop for Job<'_>{fn drop(&mut self){let mut state=self.owner.0.lock().unwrap_or_else(|e|e.into_inner());if state.active.as_ref().is_some_and(|(t,_)|t==&self.token){state.active=None;}}}
fn cancelled(flag:&AtomicBool)->Result<(),String>{if flag.load(Ordering::Acquire){Err("Cancelled".into())}else{Ok(())}}
fn schema(db:&Connection)->Result<(),String>{db.execute_batch("CREATE TABLE IF NOT EXISTS content_fingerprints(id TEXT PRIMARY KEY,source_key TEXT NOT NULL,sha256 TEXT NOT NULL)").map_err(|e|e.to_string())}
fn valid_hash(value:&str)->bool{value.len()==64&&value.bytes().all(|b|b.is_ascii_hexdigit())}
#[cfg(windows)]
struct BackgroundIo(bool);
#[cfg(windows)]
impl BackgroundIo{fn new()->Self{use windows_sys::Win32::System::Threading::{GetCurrentThread,SetThreadPriority,THREAD_MODE_BACKGROUND_BEGIN};Self(unsafe{SetThreadPriority(GetCurrentThread(),THREAD_MODE_BACKGROUND_BEGIN)!=0})}}
#[cfg(windows)]
impl Drop for BackgroundIo{fn drop(&mut self){if self.0{use windows_sys::Win32::System::Threading::{GetCurrentThread,SetThreadPriority,THREAD_MODE_BACKGROUND_END};unsafe{SetThreadPriority(GetCurrentThread(),THREAD_MODE_BACKGROUND_END);}}}}
fn fingerprint(db:&Connection,id:&str,path:&Path,cancel:&AtomicBool)->Result<(String,bool),String>{
    cancelled(cancel)?;
    let cached=db.query_row("SELECT source_key,sha256 FROM content_fingerprints WHERE id=?1",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional().map_err(|e|e.to_string())?.filter(|(_,hash)|valid_hash(hash));
    let key=match crate::audio::file_key(path){
        Ok(key)=>key,
        Err(error)=>return cached.map(|(_,hash)|(hash,true)).ok_or_else(||error.to_string()),
    };
    if let Some((old,hash))=&cached{if old==&key{return Ok((hash.clone(),false));}}
    let mut file=File::open(path).map_err(|e|e.to_string())?;
    #[cfg(windows)]
    let background=BackgroundIo::new();
    let mut sha=Sha256::new();let mut buffer=vec![0u8;256*1024];
    loop{cancelled(cancel)?;let n=file.read(&mut buffer).map_err(|e|e.to_string())?;if n==0{break;}sha.update(&buffer[..n]);std::thread::yield_now();}
    cancelled(cancel)?;
    #[cfg(windows)]
    drop(background); // Restore the pooled worker before its short SQLite write.
    if crate::audio::file_key(path).map_err(|e|e.to_string())?!=key{return Err("Source changed while fingerprinting; retry".into());}
    let hash=format!("{:x}",sha.finalize());
    db.execute("INSERT INTO content_fingerprints VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET source_key=excluded.source_key,sha256=excluded.sha256",rusqlite::params![id,key,hash]).map_err(|e|e.to_string())?;
    Ok((hash,false))
}
fn validate_json(value:&str)->Result<(),String>{
    if value.len() as u64>LIMIT{return Err("Playlist capsule exceeds 2 MB".into());}
    let data:serde_json::Value=serde_json::from_str(value).map_err(|_|"Playlist capsule is not valid JSON")?;
    if data["format"]!="tracksy-playlist"||data["version"].as_u64()!=Some(1){return Err("Unsupported playlist capsule version".into());}
    if data["entries"].as_array().is_none_or(|entries|entries.len()>10000){return Err("A capsule supports at most 10,000 tracks".into());}
    Ok(())
}
fn json_path(path:&Path)->Result<(),String>{if !path.is_absolute()||!path.extension().is_some_and(|e|e.eq_ignore_ascii_case("json")){return Err("Choose an absolute JSON file path".into());}Ok(())}
fn read_file(path:&Path)->Result<String,String>{
    json_path(path)?;let file=File::open(path).map_err(|e|e.to_string())?;
    let metadata=file.metadata().map_err(|e|e.to_string())?;
    if !metadata.is_file()||metadata.len()>LIMIT{return Err("Choose a playlist capsule of at most 2 MB".into());}
    let mut value=String::new();file.take(LIMIT+1).read_to_string(&mut value).map_err(|e|e.to_string())?;validate_json(&value)?;Ok(value)
}
fn write_file(path:&Path,value:&str)->Result<(),String>{
    json_path(path)?;validate_json(value)?;
    let parent=path.parent().ok_or("Choose an export folder")?;
    let temp=parent.join(format!(".tracksy-{}.tmp",uuid::Uuid::new_v4()));
    let mut file=OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e|e.to_string())?;
    let written=(||->std::io::Result<()>{file.write_all(value.as_bytes())?;file.sync_all()})();drop(file);
    let result=written.and_then(|_|fs::rename(&temp,path));
    if result.is_err(){let _=fs::remove_file(&temp);}result.map_err(|e|e.to_string())
}
#[derive(Clone,Serialize)]
pub struct Progress {done:usize,total:usize}
#[derive(Serialize)]
struct Failure {id:String,message:String}
#[derive(Default,Serialize)]
pub struct Fingerprints {hashes:HashMap<String,String>,errors:Vec<Failure>,failed:usize}

#[tauri::command]
pub async fn desktop_capsule_read(window:tauri::WebviewWindow)->Result<Option<String>,String>{
    tauri::async_runtime::spawn_blocking(move||{
        let Some(file)=window.app_handle().dialog().file().set_parent(&window).add_filter("Tracksy playlist",&["json"]).blocking_pick_file() else{return Ok(None);};
        read_file(&file.into_path().map_err(|e|e.to_string())?).map(Some)
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn desktop_capsule_write(name:String,value:String,window:tauri::WebviewWindow)->Result<bool,String>{
    validate_json(&value)?;
    if name.is_empty()||name.len()>400||name.contains(['/', '\\','\0']){return Err("Invalid export name".into());}
    tauri::async_runtime::spawn_blocking(move||{
        // The renderer supplies a name, never an arbitrary write path. The user chooses it here.
        let Some(file)=window.app_handle().dialog().file().set_parent(&window).add_filter("Tracksy playlist",&["json"]).set_file_name(name).blocking_save_file() else{return Ok(false);};
        write_file(&file.into_path().map_err(|e|e.to_string())?,&value)?;Ok(true)
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub fn desktop_capsule_cancel(token:String,app:tauri::AppHandle)->Result<(),String>{self::token(&token)?;app.state::<Jobs>().cancel(token);Ok(())}
#[tauri::command]
pub async fn desktop_capsule_hash(mut ids:Vec<String>,token:String,progress:tauri::ipc::Channel<Progress>,app:tauri::AppHandle)->Result<Fingerprints,String>{
    if ids.len()>10000||ids.iter().any(|id|id.is_empty()||id.len()>200){return Err("Choose at most 10,000 library tracks".into());}
    tauri::async_runtime::spawn_blocking(move||{
        let jobs=app.state::<Jobs>();let job=jobs.start(token)?;
        let state=app.state::<super::Desktop>();let mut seen=HashSet::new();ids.retain(|id|seen.insert(id.clone()));
        let tracks={let db=state.db.lock().map_err(|e|e.to_string())?;schema(&db)?;super::queue_tracks(&db,&ids)?};
        // This connection owns no library/window mutex while reading audio files.
        let db=Connection::open(state.root.join("tracksy.sqlite3")).map_err(|e|e.to_string())?;
        db.busy_timeout(Duration::from_secs(2)).map_err(|e|e.to_string())?;
        let total=tracks.len();let mut result=Fingerprints::default();let mut last=Instant::now();
        let _=progress.send(Progress{done:0,total});
        for (index,track) in tracks.into_iter().enumerate(){
            cancelled(&job.cancel)?;
            if let crate::TrackSource::Local{path}=&track.source{
                match fingerprint(&db,&track.id,path,&job.cancel){
                    Ok((hash,unavailable))=>{result.hashes.insert(track.id.clone(),hash);if unavailable{result.failed+=1;if result.errors.len()<100{result.errors.push(Failure{id:track.id,message:"Source unavailable; kept its last known fingerprint".into()});}}},
                    Err(error)=>{cancelled(&job.cancel)?;result.failed+=1;if result.errors.len()<100{result.errors.push(Failure{id:track.id,message:error});}},
                }
            }
            if last.elapsed()>=Duration::from_millis(100)||index+1==total{let _=progress.send(Progress{done:index+1,total});last=Instant::now();}
        }
        cancelled(&job.cancel)?;Ok(result)
    }).await.map_err(|e|e.to_string())?
}

#[cfg(test)]
mod tests{
    use super::*;
    struct Fixture(std::path::PathBuf);
    impl Fixture{fn new()->Self{let path=std::env::temp_dir().join(format!("tracksy-capsule-{}",uuid::Uuid::new_v4()));fs::create_dir(&path).unwrap();Self(path)}}
    impl Drop for Fixture{fn drop(&mut self){assert!(self.0.file_name().unwrap().to_string_lossy().starts_with("tracksy-capsule-"));let _=fs::remove_dir_all(&self.0);}}
    const JSON:&str=r#"{"format":"tracksy-playlist","version":1,"name":"Night","entries":[]}"#;
    #[test]fn atomic_export_replaces_only_after_validation_and_reads_back(){
        let root=Fixture::new();let path=root.0.join("playlist.json");fs::write(&path,b"original bytes").unwrap();
        assert!(write_file(&path,"invalid").is_err());assert_eq!(fs::read(&path).unwrap(),b"original bytes");
        write_file(&path,JSON).unwrap();assert_eq!(read_file(&path).unwrap(),JSON);assert_eq!(fs::read_dir(&root.0).unwrap().count(),1);
        assert!(write_file(&root.0.join("playlist.exe"),JSON).is_err());assert!(read_file(Path::new("relative.json")).is_err());
    }
    #[test]fn rejects_large_files_and_unsupported_versions(){
        let root=Fixture::new();let path=root.0.join("large.json");fs::write(&path,vec![b' ';LIMIT as usize+1]).unwrap();assert!(read_file(&path).is_err());
        assert!(validate_json(r#"{"format":"tracksy-playlist","version":2,"entries":[]}"#).is_err());
    }
    #[test]fn fingerprints_known_bytes_invalidates_changes_and_retains_disconnected_references(){
        let root=Fixture::new();let path=root.0.join("track.flac");fs::write(&path,b"abc").unwrap();
        let db=Connection::open_in_memory().unwrap();schema(&db).unwrap();let flag=AtomicBool::new(false);
        let first=fingerprint(&db,"id",&path,&flag).unwrap();assert_eq!(first,("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),false));
        assert_eq!(fingerprint(&db,"id",&path,&flag).unwrap(),first);
        fs::write(&path,b"abcd").unwrap();let second=fingerprint(&db,"id",&path,&flag).unwrap();assert_ne!(first.0,second.0);
        fs::remove_file(&path).unwrap();assert_eq!(fingerprint(&db,"id",&path,&flag).unwrap(),(second.0,true));
        assert!(fingerprint(&db,"unknown",&path,&flag).is_err());
    }
    #[test]fn cancellation_is_scoped_handles_prestart_races_and_releases_ownership(){
        let jobs=Jobs::default();jobs.cancel("early".into());assert!(jobs.start("early".into()).is_err());
        let job=jobs.start("active".into()).unwrap();assert!(jobs.start("other".into()).is_err());jobs.cancel("other".into());assert!(!job.cancel.load(Ordering::Acquire));
        jobs.cancel("active".into());assert!(cancelled(&job.cancel).is_err());drop(job);assert!(jobs.start("next".into()).is_ok());
        for n in 0..100{jobs.cancel(n.to_string());}assert_eq!(jobs.0.lock().unwrap().cancelled.len(),32);
    }
    #[cfg(windows)]
    #[test]fn background_io_restores_the_worker_priority_on_exit(){
        use windows_sys::Win32::System::Threading::{GetCurrentThread,GetThreadPriority};
        let before=unsafe{GetThreadPriority(GetCurrentThread())};
        {let _background=BackgroundIo::new();}
        assert_eq!(unsafe{GetThreadPriority(GetCurrentThread())},before);
    }
}
