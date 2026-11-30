use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

fn valid(data: &str) -> Option<Value> {
    serde_json::from_str::<Value>(data)
        .ok()
        .filter(|v| v.get("version").and_then(Value::as_u64) == Some(1))
}

pub fn load(db: &Connection, root: &Path) -> Result<Option<Value>, String> {
    let data: Option<String> = db
        .query_row("SELECT data FROM workspace WHERE id=1", [], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    // SQLite wins after an interrupted cache update; the JSON copy recovers a damaged row.
    Ok(data.as_deref().and_then(valid).or_else(|| {
        std::fs::read_to_string(root.join("session_state.json"))
            .ok()
            .as_deref()
            .and_then(valid)
    }))
}

pub fn save(db: &Connection, root: &Path, session: &Value) -> Result<(), String> {
    if session.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("Unsupported workspace version".into());
    }
    let data = serde_json::to_string(session).map_err(|e| e.to_string())?;
    if data.len() > 8_000_000 {
        return Err("Workspace is too large".into());
    }
    db.execute("INSERT INTO workspace(id,data) VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data", [&data])
        .map_err(|e| e.to_string())?;
    let cache = root.join("session_state.json");
    let temp = root.join("session_state.json.tmp");
    let result = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(data.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, &cache)
    })();
    if let Err(e) = result {
        // The committed database remains resumable if the optional fast-copy cannot be written.
        eprintln!("Workspace saved to SQLite; JSON cache unavailable: {e}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn session_cache_recovers_corruption_without_replacing_newer_database_state() {
        let root = std::env::temp_dir().join(format!("tracksy-session-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace(id INTEGER PRIMARY KEY,data TEXT NOT NULL)")
            .unwrap();
        assert_eq!(load(&db, &root).unwrap(), None);
        let session = json!({"version":1,"queue":["local-1"],"position":12345,"layout":"studio","scroll":560});
        save(&db, &root, &session).unwrap();
        assert_eq!(load(&db, &root).unwrap(), Some(session.clone()));
        db.execute("UPDATE workspace SET data='broken'", [])
            .unwrap();
        assert_eq!(load(&db, &root).unwrap(), Some(session.clone()));
        let newer = json!({"version":1,"position":98765});
        save(&db, &root, &newer).unwrap();
        std::fs::write(
            root.join("session_state.json"),
            serde_json::to_vec(&session).unwrap(),
        )
        .unwrap();
        assert_eq!(load(&db, &root).unwrap(), Some(newer));
        std::fs::write(root.join("session_state.json"), "broken").unwrap();
        assert!(save(&db, &root, &json!({"version":2})).is_err());
        assert!(load(&db, &root).unwrap().is_some());
        std::fs::remove_dir_all(root).unwrap();
    }
}
