use crate::audio::{mix, processing};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub processing: processing::Settings,
    pub mix: mix::Settings,
}
#[derive(Serialize, Deserialize)]
pub struct Binding {
    pub kind: String,
    pub target: String,
    pub profile: String,
}

pub fn schema(db: &Connection) -> Result<(), String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS sound_profiles(id TEXT PRIMARY KEY,data TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS sound_bindings(kind TEXT NOT NULL,target TEXT NOT NULL,profile TEXT NOT NULL,PRIMARY KEY(kind,target));")
        .map_err(|e| e.to_string())
}
pub fn list(db: &Connection) -> Result<Vec<Profile>, String> {
    let mut stmt = db
        .prepare("SELECT data FROM sound_profiles ORDER BY rowid")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.map(|r| serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string()))
        .collect()
}
pub fn bindings(db: &Connection) -> Result<Vec<Binding>, String> {
    let mut stmt = db
        .prepare("SELECT kind,target,profile FROM sound_bindings")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Binding {
                kind: r.get(0)?,
                target: r.get(1)?,
                profile: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.map(|r| r.map_err(|e| e.to_string())).collect()
}
pub fn save(db: &Connection, mut p: Profile) -> Result<Profile, String> {
    p.name = p.name.trim().to_string();
    if p.name.is_empty() || p.name.chars().count() > 80 || p.id.len() > 64 {
        return Err("Name this sound profile (up to 80 characters)".into());
    }
    p.processing.validate()?;
    p.mix.validate()?;
    if p.id.is_empty() {
        let count: i64 = db
            .query_row("SELECT COUNT(*) FROM sound_profiles", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if count >= 100 {
            return Err("You can save up to 100 sound profiles".into());
        }
        p.id = uuid::Uuid::new_v4().to_string();
    } else if get(db, &p.id)?.is_none() {
        return Err("Sound profile no longer exists".into());
    }
    db.execute(
        "INSERT INTO sound_profiles VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
        params![p.id, serde_json::to_string(&p).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    Ok(p)
}
pub fn get(db: &Connection, id: &str) -> Result<Option<Profile>, String> {
    let data: Option<String> = db
        .query_row("SELECT data FROM sound_profiles WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    data.map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .transpose()
}
pub fn bind(db: &Connection, b: Binding) -> Result<(), String> {
    if !["album", "playlist", "device"].contains(&b.kind.as_str())
        || b.target.is_empty()
        || b.target.len() > 2048
    {
        return Err("Invalid sound profile destination".into());
    }
    if b.profile.is_empty() {
        db.execute(
            "DELETE FROM sound_bindings WHERE kind=?1 AND target=?2",
            params![b.kind, b.target],
        )
        .map_err(|e| e.to_string())?;
    } else {
        if get(db, &b.profile)?.is_none() {
            return Err("Sound profile no longer exists".into());
        }
        db.execute("INSERT INTO sound_bindings VALUES(?1,?2,?3) ON CONFLICT(kind,target) DO UPDATE SET profile=excluded.profile",params![b.kind,b.target,b.profile]).map_err(|e|e.to_string())?;
    }
    Ok(())
}
pub fn remove(db: &mut Connection, id: &str) -> Result<(), String> {
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM sound_bindings WHERE profile=?1", [id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM sound_profiles WHERE id=?1", [id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}
pub fn resolve(
    db: &Connection,
    album: &str,
    playlist: &str,
    device: &str,
) -> Result<Option<Profile>, String> {
    // A deliberate playlist sound takes precedence over its albums and output device.
    for (kind, target) in [("playlist", playlist), ("album", album), ("device", device)] {
        let id: Option<String> = db
            .query_row(
                "SELECT profile FROM sound_bindings WHERE kind=?1 AND target=?2",
                params![kind, target],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(id) = id {
            if let Some(p) = get(db, &id)? {
                return Ok(Some(p));
            }
        }
    }
    Ok(None)
}
pub fn radar(x: f64, y: f64) -> Result<[f64; 10], String> {
    if !x.is_finite() || !y.is_finite() || !(-1.0..=1.0).contains(&x) || !(-1.0..=1.0).contains(&y)
    {
        return Err("Soundstage coordinates must be between -1 and 1".into());
    }
    let tilt = [-1., -1., -2., -3., -2., 0., 1., 3., 4., 5.];
    let punch = [6., 5., 3., 1., 0., 0., 0., 0., 0., 0.];
    Ok(std::array::from_fn(|i| {
        (x * tilt[i] + y * punch[i]).clamp(-12., 12.)
    }))
}
pub fn coordinates(gains: &[f64; 10]) -> [f32; 2] {
    let tilt = [-1., -1., -2., -3., -2., 0., 1., 3., 4., 5.];
    let punch = [6., 5., 3., 1., 0., 0., 0., 0., 0., 0.];
    let x: f64 = gains
        .iter()
        .zip(tilt)
        .map(|(gain, weight)| gain * weight)
        .sum();
    let y: f64 = gains
        .iter()
        .zip(punch)
        .map(|(gain, weight)| gain * weight)
        .sum();
    [
        ((71. * x + 20. * y) / 4570.).clamp(-1., 1.) as f32,
        ((20. * x + 70. * y) / 4570.).clamp(-1., 1.) as f32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_validate_persist_and_resolve_in_priority_order() {
        let mut db = Connection::open_in_memory().unwrap();
        schema(&db).unwrap();
        schema(&db).unwrap();
        let p = save(
            &db,
            Profile {
                id: String::new(),
                name: "Warm".into(),
                processing: processing::Settings { crossfeed_enabled:true, crossfeed:0.6, focus_enabled:true, focus:-0.25, ..Default::default() },
                mix: mix::Settings::default(),
            },
        )
        .unwrap();
        let saved = list(&db).unwrap().remove(0).processing;
        assert!(saved.crossfeed_enabled && saved.focus_enabled);
        assert_eq!(saved.crossfeed, 0.6); assert_eq!(saved.focus, -0.25);
        let q = save(
            &db,
            Profile {
                id: String::new(),
                name: "Night".into(),
                ..p.clone()
            },
        )
        .unwrap();
        bind(
            &db,
            Binding {
                kind: "device".into(),
                target: "Phones".into(),
                profile: p.id.clone(),
            },
        )
        .unwrap();
        bind(
            &db,
            Binding {
                kind: "album".into(),
                target: "Artist\0Album".into(),
                profile: q.id.clone(),
            },
        )
        .unwrap();
        assert_eq!(
            resolve(&db, "Artist\0Album", "", "Phones")
                .unwrap()
                .unwrap()
                .id,
            q.id
        );
        assert_eq!(resolve(&db, "", "", "Phones").unwrap().unwrap().id, p.id);
        bind(
            &db,
            Binding {
                kind: "playlist".into(),
                target: "Night crate".into(),
                profile: p.id.clone(),
            },
        )
        .unwrap();
        assert_eq!(
            resolve(&db, "Artist\0Album", "Night crate", "Phones")
                .unwrap()
                .unwrap()
                .id,
            p.id
        );
        bind(
            &db,
            Binding {
                kind: "playlist".into(),
                target: "Night crate".into(),
                profile: String::new(),
            },
        )
        .unwrap();
        assert_eq!(
            resolve(&db, "Artist\0Album", "Night crate", "Phones")
                .unwrap()
                .unwrap()
                .id,
            q.id
        );
        remove(&mut db, &q.id).unwrap();
        assert_eq!(bindings(&db).unwrap().len(), 1);
        let mut bad = p.clone();
        bad.processing.gains[0] = f64::NAN;
        assert!(save(&db, bad).is_err());
        assert!(radar(2., 0.).is_err());
        assert_eq!(radar(0., 0.).unwrap(), [0.; 10]);
        assert_eq!(
            radar(1., 1.).unwrap(),
            [5., 4., 1., -2., -2., 0., 1., 3., 4., 5.]
        );
        for (x, y) in [(0., 0.), (-1., 1.), (0.2, -0.7), (1., -1.)] {
            let actual = coordinates(&radar(x, y).unwrap());
            assert!((f64::from(actual[0]) - x).abs() < 0.00001);
            assert!((f64::from(actual[1]) - y).abs() < 0.00001);
        }
    }
    #[test]
    fn invalid_profiles_and_missing_binding_targets_leave_saved_sound_unchanged() {
        let db = Connection::open_in_memory().unwrap();
        schema(&db).unwrap();
        let p = save(
            &db,
            Profile {
                id: String::new(),
                name: "Original".into(),
                processing: processing::Settings::default(),
                mix: mix::Settings::default(),
            },
        )
        .unwrap();
        let mut invalid = p.clone();
        invalid.mix.seconds = 30.;
        assert!(save(&db, invalid).is_err());
        assert_eq!(get(&db, &p.id).unwrap().unwrap().name, "Original");
        assert!(bind(
            &db,
            Binding {
                kind: "playlist".into(),
                target: "Crate".into(),
                profile: "missing".into()
            }
        )
        .is_err());
        assert!(bindings(&db).unwrap().is_empty());
        assert!(radar(f64::NAN, 0.).is_err());
        assert!(radar(0., f64::INFINITY).is_err());
    }
}
