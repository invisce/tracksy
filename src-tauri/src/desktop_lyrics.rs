use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
pub fn schema(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS lyrics_cache(signature TEXT PRIMARY KEY,record TEXT NOT NULL)",
    )
    .map_err(|e| e.to_string())
}
fn key_ok(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > 2048 {
        Err("Invalid lyrics signature".into())
    } else {
        Ok(())
    }
}
pub fn get(db: &Connection, key: &str) -> Result<Option<Value>, String> {
    key_ok(key)?;
    let data: Option<String> = db
        .query_row(
            "SELECT record FROM lyrics_cache WHERE signature=?1",
            [key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(data.and_then(|s| serde_json::from_str(&s).ok()))
}
pub fn put(db: &Connection, key: &str, record: &Value) -> Result<(), String> {
    key_ok(key)?;
    if !record.is_object() || !record.get("instrumental").is_some_and(Value::is_boolean) {
        return Err("Invalid lyrics record".into());
    }
    for field in ["syncedLyrics", "plainLyrics", "lyricsfile"] {
        if record
            .get(field)
            .is_some_and(|v| !v.is_null() && !v.is_string())
        {
            return Err("Invalid lyrics text".into());
        }
    }
    let data = serde_json::to_string(record).map_err(|e| e.to_string())?;
    if data.len() > 1_000_000 {
        return Err("Lyrics record is too large".into());
    }
    db.execute("INSERT INTO lyrics_cache(signature,record) VALUES(?1,?2) ON CONFLICT(signature) DO UPDATE SET record=excluded.record",params![key,data]).map_err(|e|e.to_string())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn cache_roundtrip_replacement_and_validation() {
        let db = Connection::open_in_memory().unwrap();
        schema(&db).unwrap();
        schema(&db).unwrap();
        assert!(get(&db, "song").unwrap().is_none());
        let record = json!({"instrumental":false,"syncedLyrics":"[00:01.00]Original words"});
        put(&db, "song", &record).unwrap();
        assert_eq!(get(&db, "song").unwrap(), Some(record));
        put(&db, "song", &json!({"instrumental":true})).unwrap();
        assert_eq!(get(&db, "song").unwrap().unwrap()["instrumental"], true);
        assert!(put(&db, "", &json!({"instrumental":false})).is_err());
        assert!(put(
            &db,
            "song",
            &json!({"instrumental":false,"plainLyrics":123})
        )
        .is_err());
        assert!(put(
            &db,
            "song",
            &json!({"instrumental":false,"plainLyrics":"x".repeat(1_000_001)})
        )
        .is_err());
    }
}
