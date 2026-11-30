//! Private listening history, written away from the playback and IPC threads.
use crate::{audio::core::ListeningSample, QueueTrack};
use crossbeam_channel::{bounded, Receiver, Sender};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::PathBuf, time::Duration};

const SESSION_GAP_MS: i64 = 30 * 60 * 1000;
const QUALIFIED_MS: u64 = 30_000;
const EARLY_SKIP_MS: u64 = 15_000;
const SAMPLE_RATE: u64 = 48_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrackInfo {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
}

impl From<&QueueTrack> for TrackInfo {
    fn from(track: &QueueTrack) -> Self {
        Self {
            id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration_ms: track.duration_ms,
        }
    }
}

pub struct Observation {
    pub sample: ListeningSample,
    pub track: Option<TrackInfo>,
    pub position_ms: u64,
    pub now_ms: i64,
}

enum Command {
    Observe(Observation),
    Snapshot(Value),
    Summary(Sender<Result<Value, String>>),
    Session(String, Sender<Result<Value, String>>),
    Artist(String, Option<ArtistCursor>, Sender<Result<Value, String>>),
    Flush(Option<Observation>, Sender<Result<(), String>>),
}

#[derive(Clone, Debug, Deserialize)]
pub struct ArtistCursor {
    first_at: i64,
    id: String,
}

fn validate_artist(artist: &str, after: Option<&ArtistCursor>) -> Result<(), String> {
    if artist.trim().is_empty() || artist.len() > 4096
        || after.is_some_and(|c| c.first_at < 0 || c.id.is_empty() || c.id.len() > 4096)
    {
        return Err("Invalid artist history request".into());
    }
    Ok(())
}

#[derive(Clone)]
pub struct Recorder {
    tx: Sender<Command>,
}

impl Recorder {
    pub fn start(path: PathBuf) -> Result<Self, String> {
        let (tx, rx) = bounded(64);
        let (ready_tx, ready_rx) = bounded(1);
        std::thread::Builder::new()
            .name("listening-ledger".into())
            .spawn(move || {
                let result = Connection::open(path)
                    .map_err(|e| e.to_string())
                    .and_then(Store::new);
                match result {
                    Ok(store) => {
                        let _ = ready_tx.send(Ok(()));
                        run(store, rx);
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv().map_err(|e| e.to_string())??;
        Ok(Self { tx })
    }

    pub fn observe(&self, sample: Observation) {
        // Cumulative frame counts survive a dropped observation if SQLite is temporarily busy.
        let _ = self.tx.try_send(Command::Observe(sample));
    }

    pub fn snapshot(&self, session: &Value) -> Result<(), String> {
        self.tx
            .try_send(Command::Snapshot(audio_snapshot(session)?))
            .map_err(|e| e.to_string())
    }

    pub fn flush(&self, observation: Option<Observation>) -> Result<(), String> {
        let (tx, rx) = bounded(1);
        self.tx
            .send(Command::Flush(observation, tx))
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|e| e.to_string())?
    }

    pub fn summary(&self) -> Result<Value, String> {
        let (tx, rx) = bounded(1);
        self.tx
            .send(Command::Summary(tx))
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|e| e.to_string())?
    }

    pub fn session(&self, id: &str) -> Result<Value, String> {
        if id.len() > 128 {
            return Err("Invalid listening session".into());
        }
        let (tx, rx) = bounded(1);
        self.tx
            .send(Command::Session(id.to_string(), tx))
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|e| e.to_string())?
    }

    pub fn artist(&self, artist: String, after: Option<ArtistCursor>) -> Result<Value, String> {
        validate_artist(&artist, after.as_ref())?;
        let (tx, rx) = bounded(1);
        self.tx.send(Command::Artist(artist, after, tx)).map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?
    }
}

pub fn schema(db: &Connection) -> Result<(), String> {
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=3000;
        CREATE TABLE IF NOT EXISTS listening_sessions(
            id TEXT PRIMARY KEY, started_at INTEGER NOT NULL, last_active_at INTEGER NOT NULL,
            snapshot TEXT);
        CREATE TABLE IF NOT EXISTS listening_plays(
            id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES listening_sessions(id),
            track_id TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL,
            duration_ms INTEGER NOT NULL, started_at INTEGER NOT NULL, last_heard_at INTEGER NOT NULL,
            listened_ms INTEGER NOT NULL CHECK(listened_ms >= 0), overlap_ms INTEGER NOT NULL DEFAULT 0 CHECK(overlap_ms >= 0), ended_at INTEGER,
            outcome TEXT NOT NULL, early_skip INTEGER NOT NULL DEFAULT 0);
        CREATE INDEX IF NOT EXISTS listening_track_time ON listening_plays(track_id, started_at DESC);
        CREATE INDEX IF NOT EXISTS listening_session_time ON listening_plays(session_id, started_at);
        CREATE INDEX IF NOT EXISTS listening_artist_time ON listening_plays(artist, started_at, id);
        CREATE TABLE IF NOT EXISTS listening_hours(
            play_id TEXT NOT NULL REFERENCES listening_plays(id), hour INTEGER NOT NULL CHECK(hour BETWEEN 0 AND 23),
            listened_frames INTEGER NOT NULL, PRIMARY KEY(play_id,hour));
        CREATE TABLE IF NOT EXISTS listening_meta(key TEXT PRIMARY KEY, value INTEGER NOT NULL);
        INSERT OR IGNORE INTO listening_meta(key,value) VALUES('started_at',CAST(strftime('%s','now') AS INTEGER)*1000);")
        .map_err(|e| e.to_string())?;
    let mut columns = db
        .prepare("PRAGMA table_info(listening_plays)")
        .map_err(|e| e.to_string())?;
    let has_overlap = columns
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
        .iter()
        .any(|name| name == "overlap_ms");
    drop(columns);
    if !has_overlap {
        db.execute("ALTER TABLE listening_plays ADD COLUMN overlap_ms INTEGER NOT NULL DEFAULT 0 CHECK(overlap_ms >= 0)",[]).map_err(|e|e.to_string())?;
    }
    Ok(())
}

fn audio_snapshot(session: &Value) -> Result<Value, String> {
    if session.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("Unsupported workspace version".into());
    }
    let mut result = json!({"version":1});
    for field in [
        "queue",
        "current",
        "position",
        "volume",
        "shuffle",
        "repeat",
        "processing",
        "mix",
        "activeCrate",
    ] {
        if let Some(value) = session.get(field) {
            result[field] = value.clone();
        }
    }
    if serde_json::to_vec(&result)
        .map_err(|e| e.to_string())?
        .len()
        > 8_000_000
    {
        return Err("Listening session is too large".into());
    }
    Ok(result)
}

struct Active {
    id: String,
    generation: u64,
    session_id: String,
    track: TrackInfo,
    started_at: i64,
    last_heard_at: i64,
    frames: u64,
    overlap_frames: u64,
    hours: [u64; 24],
    position_ms: u64,
    skipped: bool,
    persisted_frames: u64,
}

struct Store {
    db: Connection,
    previous: Option<ListeningSample>,
    active: Option<Active>,
    session: Option<(String, i64)>,
    snapshot: Option<Value>,
    finished: Option<(u64, String, u64)>,
    skipped_generation: Option<u64>,
}

impl Store {
    fn new(db: Connection) -> Result<Self, String> {
        schema(&db)?;
        db.execute("UPDATE listening_plays SET ended_at=last_heard_at,outcome='interrupted' WHERE ended_at IS NULL", []).map_err(|e|e.to_string())?;
        let session = db.query_row("SELECT id,last_active_at FROM listening_sessions ORDER BY last_active_at DESC LIMIT 1", [], |row| Ok((row.get(0)?,row.get(1)?))).optional().map_err(|e| e.to_string())?;
        Ok(Self {
            db,
            previous: None,
            active: None,
            session,
            snapshot: None,
            finished: None,
            skipped_generation: None,
        })
    }

    fn observe(&mut self, observation: Observation) -> Result<(), String> {
        if let Some(generation) = observation.sample.skipped_generation {
            self.skip(generation)?;
        }
        let same_generation = self
            .previous
            .as_ref()
            .is_some_and(|previous| previous.generation == observation.sample.generation);
        // The decoder clears its identity while the old generation's final counter is pending.
        if same_generation && observation.sample.track_id.is_none() {
            return Ok(());
        }
        let same_play = same_generation
            && self
                .previous
                .as_ref()
                .is_some_and(|previous| previous.track_id == observation.sample.track_id);
        let frames = if same_play {
            observation
                .sample
                .consumed_frames
                .saturating_sub(self.previous.as_ref().unwrap().consumed_frames)
        } else if !same_generation {
            observation
                .sample
                .consumed_frames
                .saturating_sub(observation.sample.generation_start_frames)
        } else {
            0
        };
        if !same_play {
            if let Some(previous) = &self.previous {
                if let Some((_, end)) = observation
                    .sample
                    .previous_generation_end
                    .filter(|(generation, _)| *generation == previous.generation)
                {
                    let remaining = end.saturating_sub(previous.consumed_frames);
                    let position = self
                        .active
                        .as_ref()
                        .map(|active| {
                            active
                                .position_ms
                                .saturating_add(remaining.saturating_mul(1000) / SAMPLE_RATE)
                        })
                        .unwrap_or(0);
                    self.heard(
                        remaining,
                        position,
                        observation
                            .now_ms
                            .saturating_sub(sql_integer(frames.saturating_mul(1000) / SAMPLE_RATE)),
                    )?;
                }
            }
            self.finish(observation.now_ms, "changed")?;
        }
        self.previous = Some(observation.sample);
        if self.active.as_ref().is_some_and(|active| {
            observation.now_ms.saturating_sub(active.last_heard_at) >= SESSION_GAP_MS
        }) {
            self.finish(observation.now_ms, "paused")?;
            self.session = None;
        }
        if frames == 0 {
            if let Some(active) = &mut self.active {
                active.position_ms = observation.position_ms;
            }
            return Ok(());
        }
        let Some(track) = observation.track.filter(|track| {
            self.previous
                .as_ref()
                .and_then(|sample| sample.track_id.as_ref())
                == Some(&track.id)
        }) else {
            return Ok(());
        };
        if self.active.is_none() {
            let started_at = observation
                .now_ms
                .saturating_sub(sql_integer(frames.saturating_mul(1000) / SAMPLE_RATE));
            let session_id = self.ensure_session(started_at)?;
            let sample = self.previous.as_ref().unwrap();
            let overlap_frames = if self
                .finished
                .as_ref()
                .is_some_and(|(generation, _, _)| *generation == sample.generation)
            {
                0
            } else {
                sample.overlap_frames
            };
            self.active = Some(Active {
                id: uuid::Uuid::new_v4().to_string(),
                generation: sample.generation,
                session_id,
                track,
                started_at,
                last_heard_at: observation.now_ms,
                frames: 0,
                overlap_frames,
                hours: [0; 24],
                position_ms: observation.position_ms,
                skipped: false,
                persisted_frames: 0,
            });
        }
        self.heard(frames, observation.position_ms, observation.now_ms)
    }

    fn heard(&mut self, frames: u64, position_ms: u64, now_ms: i64) -> Result<(), String> {
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        if frames == 0 {
            return Ok(());
        }
        active.frames = active.frames.saturating_add(frames);
        active.last_heard_at = now_ms;
        active.position_ms = position_ms;
        let hour: u8 = self
            .db
            .query_row(
                "SELECT CAST(strftime('%H',?1/1000,'unixepoch','localtime') AS INTEGER)",
                [now_ms],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        active.hours[usize::from(hour.min(23))] =
            active.hours[usize::from(hour.min(23))].saturating_add(frames);
        if let Some((_, last_active)) = &mut self.session {
            *last_active = now_ms;
        }
        if active.frames.saturating_sub(active.persisted_frames) >= SAMPLE_RATE {
            self.flush(None, "playing")?;
        }
        Ok(())
    }

    fn ensure_session(&mut self, now_ms: i64) -> Result<String, String> {
        if let Some((id, last_active)) = &self.session {
            if now_ms >= *last_active && now_ms - *last_active < SESSION_GAP_MS {
                return Ok(id.clone());
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        let snapshot = self.snapshot.as_ref().map(Value::to_string);
        self.db.execute("INSERT INTO listening_sessions(id,started_at,last_active_at,snapshot) VALUES(?1,?2,?2,?3)", params![id,now_ms,snapshot]).map_err(|e|e.to_string())?;
        self.session = Some((id.clone(), now_ms));
        Ok(id)
    }

    fn snapshot(&mut self, snapshot: Value) -> Result<(), String> {
        if self.snapshot.as_ref() == Some(&snapshot) {
            return Ok(());
        }
        if let Some(active) = &self.active {
            self.db
                .execute(
                    "UPDATE listening_sessions SET snapshot=?1 WHERE id=?2",
                    params![snapshot.to_string(), active.session_id],
                )
                .map_err(|e| e.to_string())?;
        }
        self.snapshot = Some(snapshot);
        Ok(())
    }

    fn flush(&mut self, ended_at: Option<i64>, outcome: &str) -> Result<(), String> {
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        let listened_ms = active.frames.saturating_mul(1000) / SAMPLE_RATE;
        let overlap_ms = active.overlap_frames.saturating_mul(1000) / SAMPLE_RATE;
        let early_skip = ended_at.is_some()
            && active.skipped
            && listened_ms.saturating_add(overlap_ms) < EARLY_SKIP_MS;
        let mut snapshot = self.snapshot.clone();
        if let Some(value) = &mut snapshot {
            // A track-change snapshot can arrive before the previous play is finalized.
            let current = value
                .get("current")
                .and_then(Value::as_u64)
                .and_then(|index| usize::try_from(index).ok());
            if current
                .and_then(|index| value.get("queue").and_then(Value::as_array)?.get(index))
                .and_then(Value::as_str)
                == Some(active.track.id.as_str())
            {
                value["position"] = json!(active.position_ms);
            }
        }
        let transaction = self.db.transaction().map_err(|e| e.to_string())?;
        transaction.execute("INSERT INTO listening_plays(id,session_id,track_id,title,artist,album,duration_ms,started_at,last_heard_at,listened_ms,overlap_ms,ended_at,outcome,early_skip)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
            ON CONFLICT(id) DO UPDATE SET last_heard_at=excluded.last_heard_at,listened_ms=excluded.listened_ms,overlap_ms=excluded.overlap_ms,ended_at=excluded.ended_at,outcome=excluded.outcome,early_skip=excluded.early_skip",
            params![active.id,active.session_id,active.track.id,active.track.title,active.track.artist,active.track.album,sql_integer(active.track.duration_ms),active.started_at,active.last_heard_at,sql_integer(listened_ms),sql_integer(overlap_ms),ended_at,outcome,early_skip]).map_err(|e|e.to_string())?;
        for (hour, frames) in active
            .hours
            .iter()
            .enumerate()
            .filter(|(_, frames)| **frames > 0)
        {
            transaction.execute("INSERT INTO listening_hours(play_id,hour,listened_frames) VALUES(?1,?2,?3) ON CONFLICT(play_id,hour) DO UPDATE SET listened_frames=excluded.listened_frames", params![active.id,hour as i64,sql_integer(*frames)]).map_err(|e|e.to_string())?;
        }
        transaction.execute("UPDATE listening_sessions SET last_active_at=?1,snapshot=COALESCE(?2,snapshot) WHERE id=?3", params![active.last_heard_at,snapshot.as_ref().map(Value::to_string),active.session_id]).map_err(|e|e.to_string())?;
        transaction.commit().map_err(|e| e.to_string())?;
        active.persisted_frames = active.frames;
        Ok(())
    }

    fn finish(&mut self, now_ms: i64, reason: &str) -> Result<(), String> {
        let Some(active) = &self.active else {
            return Ok(());
        };
        let reason = if active.skipped {
            "skipped"
        } else if active.track.duration_ms > 0
            && active.position_ms.saturating_add(1000) >= active.track.duration_ms
        {
            "completed"
        } else {
            reason
        };
        self.flush(Some(now_ms), reason)?;
        self.finished = self.active.take().map(|active| {
            (
                active.generation,
                active.id,
                active
                    .frames
                    .saturating_add(active.overlap_frames)
                    .saturating_mul(1000)
                    / SAMPLE_RATE,
            )
        });
        Ok(())
    }

    fn skip(&mut self, generation: u64) -> Result<(), String> {
        if self.skipped_generation == Some(generation) {
            return Ok(());
        }
        self.skipped_generation = Some(generation);
        if let Some(active) = &mut self.active {
            if active.generation == generation {
                active.skipped = true;
                return Ok(());
            }
        }
        // A warm next track can reach the output before the successful command reports its skip.
        if let Some((finished_generation, id, listened_ms)) = &self.finished {
            if *finished_generation == generation {
                self.db
                    .execute(
                        "UPDATE listening_plays SET outcome='skipped',early_skip=?1 WHERE id=?2",
                        params![*listened_ms < EARLY_SKIP_MS, id],
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn close(&mut self, observation: Option<Observation>, now_ms: i64) -> Result<(), String> {
        if let Some(observation) = observation {
            if observation.sample.track_id.is_none()
                && self
                    .previous
                    .as_ref()
                    .is_some_and(|previous| previous.generation == observation.sample.generation)
            {
                let frames = observation
                    .sample
                    .consumed_frames
                    .saturating_sub(self.previous.as_ref().unwrap().consumed_frames);
                let position = self
                    .active
                    .as_ref()
                    .map(|active| {
                        active
                            .position_ms
                            .saturating_add(frames.saturating_mul(1000) / SAMPLE_RATE)
                    })
                    .unwrap_or(0);
                self.heard(frames, position, observation.now_ms)?;
                self.previous.as_mut().unwrap().consumed_frames =
                    observation.sample.consumed_frames;
            }
            self.observe(observation)?;
        }
        self.finish(now_ms, "closed")
    }

    fn learned_preferences(&self) -> Result<Vec<Value>,String> {
        let mut query=self.db.prepare("WITH labels AS (
            SELECT track_id,title,artist,(listened_ms+overlap_ms>=30000) AS positive FROM listening_plays
            WHERE ended_at IS NOT NULL AND ended_at>=started_at AND listened_ms>=0 AND overlap_ms>=0
            AND early_skip IN(0,1) AND NOT(early_skip=1 AND listened_ms+overlap_ms>=30000)
            AND (listened_ms+overlap_ms>=30000 OR early_skip=1)),
            totals AS (SELECT COALESCE(SUM(positive),0) AS listens,COALESCE(SUM(1-positive),0) AS skips FROM labels)
            SELECT track_id,MAX(title),MAX(artist),SUM(positive),SUM(1-positive),totals.listens,totals.skips
            FROM labels CROSS JOIN totals GROUP BY track_id HAVING COUNT(*)>=3").map_err(|e|e.to_string())?;
        let mut preferences=query.query_map([],|r|{
            let positive=r.get::<_,i64>(3)? as u64;let negative=r.get::<_,i64>(4)? as u64;
            Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,
                preference_score(positive,negative,r.get::<_,i64>(5)? as u64,r.get::<_,i64>(6)? as u64),positive,negative))
        }).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
        preferences.sort_by(|a,b|b.3.total_cmp(&a.3).then_with(||a.0.cmp(&b.0)));
        Ok(preferences.into_iter().take(12).map(|(id,title,artist,score,listens,skips)|json!({
            "id":id,"title":title,"artist":artist,"score":score,"examples":listens+skips,"listens":listens,"skips":skips
        })).collect())
    }

    fn summary(&mut self, now_ms: i64) -> Result<Value, String> {
        self.flush(None, "playing")?;
        let totals = self.db.query_row("SELECT COALESCE(SUM(listened_ms),0),COALESCE(SUM(listened_ms+overlap_ms>=?1),0),COALESCE(SUM(early_skip),0) FROM listening_plays", [QUALIFIED_MS as i64], |row| Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?))).map_err(|e|e.to_string())?;
        let top_tracks = track_rows(&self.db, "SELECT track_id,title,artist,SUM(listened_ms+overlap_ms>=30000),SUM(listened_ms+overlap_ms),MAX(last_heard_at) FROM listening_plays GROUP BY track_id HAVING SUM(listened_ms+overlap_ms>=30000)>0 ORDER BY SUM(listened_ms+overlap_ms) DESC LIMIT 20", [])?;
        let mut artists = self.db.prepare("SELECT artist,SUM(listened_ms+overlap_ms>=30000),SUM(listened_ms+overlap_ms) FROM listening_plays GROUP BY artist HAVING SUM(listened_ms+overlap_ms>=30000)>0 ORDER BY SUM(listened_ms+overlap_ms) DESC LIMIT 12").map_err(|e|e.to_string())?;
        let top_artists = artists.query_map([], |row| Ok(json!({"artist":row.get::<_,String>(0)?,"plays":row.get::<_,i64>(1)?,"listened_ms":row.get::<_,i64>(2)?}))).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
        let mut hours: Vec<Value> = (0..24)
            .map(|hour| json!({"hour":hour,"listened_ms":0,"plays":0,"top_artist":null}))
            .collect();
        let mut hourly = self.db.prepare("WITH artists AS (
            SELECT h.hour,p.artist,ROW_NUMBER() OVER(PARTITION BY h.hour ORDER BY SUM(h.listened_frames) DESC,p.artist) AS rank
            FROM listening_hours h JOIN listening_plays p ON p.id=h.play_id GROUP BY h.hour,p.artist),
            hours AS (SELECT h.hour,SUM(h.listened_frames)/48 AS heard,COUNT(DISTINCT CASE WHEN p.listened_ms+p.overlap_ms>=30000 THEN p.id END) AS plays
            FROM listening_hours h JOIN listening_plays p ON p.id=h.play_id GROUP BY h.hour)
            SELECT h.hour,h.heard,h.plays,a.artist FROM hours h JOIN artists a ON a.hour=h.hour AND a.rank=1").map_err(|e|e.to_string())?;
        let hour_rows = hourly.query_map([], |row| Ok((row.get::<_,u8>(0)? as usize,json!({"hour":row.get::<_,u8>(0)?,"listened_ms":row.get::<_,i64>(1)?,"plays":row.get::<_,i64>(2)?,"top_artist":row.get::<_,String>(3)?})))).map_err(|e|e.to_string())?;
        for row in hour_rows {
            let (hour, value) = row.map_err(|e| e.to_string())?;
            hours[hour] = value;
        }
        let instant_skips = track_rows(&self.db, "WITH recent AS (SELECT *,ROW_NUMBER() OVER(PARTITION BY track_id ORDER BY started_at DESC,rowid DESC) AS rank FROM listening_plays WHERE ended_at IS NOT NULL)
            SELECT track_id,title,artist,COUNT(*),SUM(listened_ms+overlap_ms),MAX(last_heard_at) FROM recent WHERE rank<=3 GROUP BY track_id HAVING COUNT(*)=3 AND SUM(early_skip)=3 ORDER BY MAX(last_heard_at) DESC LIMIT 20", [])?;
        let obsessions = track_rows(&self.db, "WITH sequence AS (SELECT *,LAG(track_id) OVER(ORDER BY started_at,rowid) AS prior_id,LAG(session_id) OVER(ORDER BY started_at,rowid) AS prior_session,LAG(listened_ms+overlap_ms) OVER(ORDER BY started_at,rowid) AS prior_heard FROM listening_plays)
            SELECT track_id,title,artist,COUNT(*),SUM(listened_ms+overlap_ms),MAX(last_heard_at) FROM sequence WHERE track_id=prior_id AND session_id=prior_session AND listened_ms+overlap_ms>=30000 AND prior_heard>=30000 GROUP BY track_id ORDER BY COUNT(*) DESC LIMIT 20", [])?;
        let ghost_favorites = track_rows(&self.db, "SELECT track_id,title,artist,SUM(listened_ms+overlap_ms>=30000),SUM(listened_ms+overlap_ms),MAX(last_heard_at) FROM listening_plays GROUP BY track_id HAVING SUM(listened_ms+overlap_ms>=30000)>=5 AND MAX(last_heard_at)<?1 ORDER BY SUM(listened_ms+overlap_ms) DESC LIMIT 20", [now_ms - 90 * 24 * 60 * 60 * 1000])?;
        let mut sessions = self.db.prepare("SELECT s.id,s.started_at,s.last_active_at,COALESCE(SUM(p.listened_ms),0),COALESCE(SUM(p.listened_ms+p.overlap_ms>=30000),0),COUNT(DISTINCT p.track_id),s.snapshot IS NOT NULL FROM listening_sessions s LEFT JOIN listening_plays p ON s.id=p.session_id GROUP BY s.id ORDER BY s.last_active_at DESC LIMIT 50").map_err(|e|e.to_string())?;
        let session_rows = sessions.query_map([], |row| Ok(json!({"id":row.get::<_,String>(0)?,"started_at":row.get::<_,i64>(1)?,"ended_at":row.get::<_,i64>(2)?,"listened_ms":row.get::<_,i64>(3)?,"plays":row.get::<_,i64>(4)?,"track_count":row.get::<_,i64>(5)?,"restorable":row.get::<_,bool>(6)?}))).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
        let started_at: i64 = self
            .db
            .query_row(
                "SELECT value FROM listening_meta WHERE key='started_at'",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(
            json!({"learned_preferences":self.learned_preferences()?,"listened_ms":totals.0,"play_count":totals.1,"early_skips":totals.2,"top_tracks":top_tracks,"top_artists":top_artists,"hours":hours,"instant_skips":instant_skips,"obsessions":obsessions,"ghost_favorites":ghost_favorites,"sessions":session_rows,"started_at":started_at}),
        )
    }

    fn session(&self, id: &str) -> Result<Value, String> {
        let snapshot: Option<String> = self
            .db
            .query_row(
                "SELECT snapshot FROM listening_sessions WHERE id=?1",
                [id],
                |row| row.get(0),
            )
            .map_err(|_| "Listening session was not found".to_string())?;
        let value: Value = serde_json::from_str(
            snapshot
                .as_deref()
                .ok_or("This session has no saved queue")?,
        )
        .map_err(|e| e.to_string())?;
        audio_snapshot(&value)
    }

    fn artist(&mut self, artist: &str, after: Option<&ArtistCursor>) -> Result<Value, String> {
        validate_artist(artist, after)?;
        self.flush(None, "playing")?;
        // Discovery is the first recorded 30-second visit, not an inferred first-ever listen.
        const CATALOG: &str = "WITH visits AS (
            SELECT *,ROW_NUMBER() OVER(PARTITION BY track_id ORDER BY started_at,id) AS ordinal
            FROM listening_plays WHERE artist=?1 AND listened_ms+overlap_ms>=30000),
            catalog AS (SELECT track_id AS id,MIN(started_at) AS first_at,
            MAX(CASE WHEN ordinal=1 THEN title END) AS title,
            MAX(CASE WHEN ordinal=1 THEN album END) AS album,
            COUNT(*) AS plays,SUM(listened_ms+overlap_ms) AS listened_ms
            FROM visits GROUP BY track_id) ";
        let summary = self.db.query_row(&format!("{CATALOG} SELECT COUNT(*),COALESCE(SUM(plays),0),COALESCE(SUM(listened_ms),0) FROM catalog"), [artist], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?))).map_err(|e|e.to_string())?;
        let mut statement = self.db.prepare(&format!("{CATALOG} SELECT id,title,album,first_at,plays,listened_ms FROM catalog
            WHERE ?2 IS NULL OR first_at>?2 OR (first_at=?2 AND id>?3)
            ORDER BY first_at,id LIMIT 101")).map_err(|e|e.to_string())?;
        let mut tracks = statement.query_map(params![artist,after.map(|c|c.first_at),after.map(|c|c.id.as_str())], |r| Ok(json!({"id":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,"album":r.get::<_,String>(2)?,"first_at":r.get::<_,i64>(3)?,"plays":r.get::<_,i64>(4)?,"listened_ms":r.get::<_,i64>(5)?}))).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
        let next = if tracks.len()>100 {
            tracks.truncate(100);
            let last = tracks.last().unwrap();
            json!({"first_at":last["first_at"],"id":last["id"]})
        } else { Value::Null };
        Ok(json!({"artist":artist,"track_count":summary.0,"plays":summary.1,"listened_ms":summary.2,"tracks":tracks,"next":next}))
    }
}

fn track_rows<P: rusqlite::Params>(
    db: &Connection,
    query: &str,
    parameters: P,
) -> Result<Vec<Value>, String> {
    let mut statement = db.prepare(query).map_err(|e| e.to_string())?;
    let rows = statement.query_map(parameters, |row| Ok(json!({"id":row.get::<_,String>(0)?,"title":row.get::<_,String>(1)?,"artist":row.get::<_,String>(2)?,"plays":row.get::<_,i64>(3)?,"listened_ms":row.get::<_,i64>(4)?,"last_played_at":row.get::<_,i64>(5)?}))).map_err(|e|e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

fn sql_integer(value: u64) -> i64 {
    value.min(i64::MAX as u64) as i64
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

fn run(mut store: Store, rx: Receiver<Command>) {
    while let Ok(command) = rx.recv() {
        let result = match command {
            Command::Observe(observation) => store.observe(observation),
            Command::Snapshot(snapshot) => store.snapshot(snapshot),
            Command::Summary(reply) => {
                let _ = reply.send(store.summary(now_ms()));
                Ok(())
            }
            Command::Session(id, reply) => {
                let result = store
                    .flush(None, "playing")
                    .and_then(|_| store.session(&id));
                let _ = reply.send(result);
                Ok(())
            }
            Command::Artist(artist, after, reply) => {
                let _ = reply.send(store.artist(&artist, after.as_ref()));
                Ok(())
            }
            Command::Flush(observation, reply) => {
                let result = store.close(observation, now_ms());
                let _ = reply.send(result);
                Ok(())
            }
        };
        if let Err(error) = result {
            eprintln!("Listening history could not be saved: {error}");
        }
    }
    let _ = store.finish(now_ms(), "closed");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn artist_visit(s: &Store, id: &str, track: &str, artist: &str, at: i64, heard: i64, overlap: i64) {
        s.db.execute("INSERT OR IGNORE INTO listening_sessions(id,started_at,last_active_at) VALUES('fixture',0,999999)", []).unwrap();
        s.db.execute("INSERT INTO listening_plays(id,session_id,track_id,title,artist,album,duration_ms,started_at,last_heard_at,listened_ms,overlap_ms,ended_at,outcome) VALUES(?1,'fixture',?2,?3,?4,'First album',180000,?5,?5+?6,?6,?7,?5+?6,'completed')",params![id,track,format!("Song {track}"),artist,at,heard,overlap]).unwrap();
    }
    #[test]
    fn learned_preferences_ignore_short_neutral_visits_and_require_three_labels(){
        let s=store();
        for n in 0..2 { artist_visit(&s,&format!("positive-{n}"),"liked","Artist",1000+n*100000,60000,0); }
        assert!(s.learned_preferences().unwrap().is_empty());
        artist_visit(&s,"third","liked","Artist",400000,60000,0);
        for n in 0..4 { artist_visit(&s,&format!("neutral-{n}"),"neutral","Other",500000+n*100000,20000,0); }
        let report=s.learned_preferences().unwrap();assert_eq!(report.len(),1);assert_eq!(report[0]["examples"],3);assert_eq!(report[0]["id"],"liked");
    }
    #[test]
    fn preferences_pool_other_tracks_without_counting_corrupt_or_neutral_outcomes(){
        let s=store();
        for n in 0..3 {artist_visit(&s,&format!("positive-{n}"),"liked","Artist",n*100000,60000,0);}
        for n in 0..8 {
            let id=format!("skip-{n}");artist_visit(&s,&id,"other","Other",500000+n*100000,1000,0);
            s.db.execute("UPDATE listening_plays SET early_skip=1 WHERE id=?1",[id]).unwrap();
        }
        artist_visit(&s,"corrupt","liked","Artist",2000000,60000,0);
        s.db.execute("UPDATE listening_plays SET early_skip=1 WHERE id='corrupt'",[]).unwrap();
        let report=s.learned_preferences().unwrap();
        let liked=report.iter().find(|t|t["id"]=="liked").unwrap();
        assert_eq!(liked["examples"],3);assert_eq!(liked["listens"],3);assert_eq!(liked["skips"],0);
        assert!((liked["score"].as_f64().unwrap()-preference_score(3,0,3,8)).abs()<1e-12);
        assert!(liked["score"].as_f64().unwrap()<5.0/7.0);
    }
    #[test]
    fn artist_gateway_excludes_short_visits_and_keeps_first_qualifying_metadata() {
        let mut s=store();
        let artist="O'Brien & 東京";
        artist_visit(&s,"short","a",artist,1000,29999,0);
        artist_visit(&s,"first","b",artist,2000,20000,10000);
        artist_visit(&s,"later","b",artist,4000,40000,0);
        s.db.execute("UPDATE listening_plays SET title='Renamed later',album='Later album' WHERE id='later'",[]).unwrap();
        artist_visit(&s,"second","a",artist,3000,30000,0);
        artist_visit(&s,"other","x","Different artist",0,90000,0);
        let page=s.artist(artist,None).unwrap();
        assert_eq!(page["track_count"],2);
        assert_eq!(page["plays"],3);
        assert_eq!(page["listened_ms"],100000);
        assert_eq!(page["tracks"][0]["id"],"b");
        assert_eq!(page["tracks"][0]["first_at"],2000);
        assert_eq!(page["tracks"][0]["title"],"Song b");
        assert_eq!(page["tracks"][0]["album"],"First album");
        assert_eq!(page["tracks"][0]["plays"],2);
        assert!(page["next"].is_null());
        assert_eq!(s.artist("unknown",None).unwrap()["tracks"],json!([]));
        assert_eq!(s.artist("' OR 1=1 --",None).unwrap()["track_count"],0);
    }
    #[test]
    fn artist_pages_have_stable_ties_and_flush_the_current_visit() {
        let mut s=store();
        for i in (0..205).rev(){let id=format!("{i:03}");artist_visit(&s,&id,&id,"Pages",1000,30000,0);}
        let mut page=s.artist("Pages",None).unwrap();let mut ids=Vec::new();
        loop {
            assert_eq!(page["track_count"],205);
            assert!(page["tracks"].as_array().unwrap().len()<=100);
            ids.extend(page["tracks"].as_array().unwrap().iter().map(|t|t["id"].as_str().unwrap().to_string()));
            if page["next"].is_null(){break;}
            let cursor:ArtistCursor=serde_json::from_value(page["next"].clone()).unwrap();
            page=s.artist("Pages",Some(&cursor)).unwrap();
        }
        assert_eq!(ids,(0..205).map(|i|format!("{i:03}")).collect::<Vec<_>>());
        observe(&mut s,1,"active",0,0,100000);
        observe(&mut s,1,"active",30000,30000,130000);
        assert_eq!(s.artist("Artist",None).unwrap()["tracks"][0]["id"],"active");
        assert!(s.artist(" ",None).is_err());
        assert!(s.artist(&"x".repeat(4097),None).is_err());
        assert!(s.artist("Pages",Some(&ArtistCursor{first_at:-1,id:"000".into()})).is_err());
    }
    #[test]
    fn artist_request_round_trips_through_the_ledger_worker() {
        let s=store();
        artist_visit(&s,"visit","track","O'Brien & 東京",1000,30000,0);
        let (tx,rx)=bounded(64);
        let worker=std::thread::spawn(move||run(s,rx));
        let recorder=Recorder{tx};
        let page=recorder.artist("O'Brien & 東京".into(),None).unwrap();
        assert_eq!(page["tracks"][0]["id"],"track");
        assert_eq!(page["artist"],"O'Brien & 東京");
        assert!(recorder.artist("".into(),None).is_err());
        drop(recorder);
        worker.join().unwrap();
    }
    fn store() -> Store {
        Store::new(Connection::open_in_memory().unwrap()).unwrap()
    }
    fn observe(
        store: &mut Store,
        generation: u64,
        id: &str,
        consumed_ms: u64,
        position_ms: u64,
        now: i64,
    ) {
        observe_overlap(store, generation, id, consumed_ms, position_ms, now, 0);
    }
    fn observe_overlap(
        store: &mut Store,
        generation: u64,
        id: &str,
        consumed_ms: u64,
        position_ms: u64,
        now: i64,
        overlap_ms: u64,
    ) {
        let (generation_start_frames, previous_generation_end) = match &store.previous {
            Some(previous) if previous.generation == generation => (
                previous.generation_start_frames,
                previous.previous_generation_end,
            ),
            Some(previous) => (
                consumed_ms * 48,
                Some((previous.generation, consumed_ms * 48)),
            ),
            None => (0, None),
        };
        store
            .observe(Observation {
                sample: ListeningSample {
                    track_id: Some(id.into()),
                    generation,
                    consumed_frames: consumed_ms * 48,
                    overlap_frames: overlap_ms * 48,
                    generation_start_frames,
                    previous_generation_end,
                    skipped_generation: None,
                },
                track: Some(TrackInfo {
                    id: id.into(),
                    title: format!("Track {id}"),
                    artist: "Artist".into(),
                    album: "Album".into(),
                    duration_ms: 180_000,
                }),
                position_ms,
                now_ms: now,
            })
            .unwrap();
    }
    #[test]
    fn thirty_second_threshold_is_exact_and_repeated_flushes_are_idempotent() {
        let mut s = store();
        observe(&mut s, 1, "a", 0, 0, 1000);
        observe(&mut s, 1, "a", 29_999, 29_999, 30_999);
        assert_eq!(s.summary(31_000).unwrap()["play_count"], 0);
        observe(&mut s, 1, "a", 30_000, 30_000, 31_000);
        for _ in 0..3 {
            assert_eq!(s.summary(31_000).unwrap()["play_count"], 1);
        }
        assert_eq!(s.summary(31_000).unwrap()["listened_ms"], 30_000);
    }
    #[test]
    fn generation_boundaries_keep_first_and_final_consumed_frames_through_decoder_handoff() {
        let mut s = store();
        observe(&mut s, 1, "a", 29_900, 29_900, 29_900);
        let prior = s.previous.clone().unwrap();
        s.observe(Observation {
            sample: ListeningSample {
                track_id: None,
                consumed_frames: 30_000 * 48,
                skipped_generation: Some(1),
                ..prior.clone()
            },
            track: None,
            position_ms: 0,
            now_ms: 30_000,
        })
        .unwrap();
        assert_eq!(s.active.as_ref().unwrap().frames, 29_900 * 48);
        s.observe(Observation {
            sample: ListeningSample {
                track_id: Some("b".into()),
                generation: 2,
                consumed_frames: 30_100 * 48,
                generation_start_frames: 30_000 * 48,
                previous_generation_end: Some((1, 30_000 * 48)),
                skipped_generation: Some(1),
                ..prior
            },
            track: Some(TrackInfo {
                id: "b".into(),
                title: "Track b".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_ms: 180_000,
            }),
            position_ms: 100,
            now_ms: 30_100,
        })
        .unwrap();
        let report = s.summary(30_100).unwrap();
        assert_eq!(report["play_count"], 1);
        assert_eq!(report["top_tracks"][0]["listened_ms"], 30_000);
        assert_eq!(report["listened_ms"], 30_100);
        assert_eq!(s.active.as_ref().unwrap().frames, 100 * 48);
        assert_eq!(report["early_skips"], 0);
    }
    #[test]
    fn clearing_the_queue_finalizes_the_last_audible_buffer_and_the_shared_skip_marker() {
        let mut s = store();
        observe(&mut s, 1, "a", 14_900, 14_900, 14_900);
        let prior = s.previous.clone().unwrap();
        s.observe(Observation {
            sample: ListeningSample {
                track_id: None,
                generation: 2,
                consumed_frames: 14_999 * 48,
                generation_start_frames: 14_999 * 48,
                previous_generation_end: Some((1, 14_999 * 48)),
                skipped_generation: Some(1),
                ..prior
            },
            track: None,
            position_ms: 0,
            now_ms: 14_999,
        })
        .unwrap();
        assert!(s.active.is_none());
        let report = s.summary(14_999).unwrap();
        assert_eq!(report["early_skips"], 1);
        assert_eq!(report["listened_ms"], 14_999);
    }
    #[test]
    fn normal_exit_flushes_the_final_partial_second_even_if_a_decoder_is_pending() {
        let mut s = store();
        observe(&mut s, 1, "a", 29_900, 29_900, 29_900);
        let prior = s.previous.clone().unwrap();
        s.close(
            Some(Observation {
                sample: ListeningSample {
                    track_id: None,
                    consumed_frames: 30_000 * 48,
                    ..prior
                },
                track: None,
                position_ms: 0,
                now_ms: 30_000,
            }),
            30_000,
        )
        .unwrap();
        assert!(s.active.is_none());
        assert_eq!(s.summary(30_000).unwrap()["play_count"], 1);
        assert_eq!(
            s.db.query_row(
                "SELECT listened_ms,outcome FROM listening_plays",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            )
            .unwrap(),
            (30_000, "closed".into())
        );
    }
    #[test]
    fn seek_and_pause_do_not_count_time_and_same_track_replay_is_separate() {
        let mut s = store();
        observe(&mut s, 1, "a", 0, 0, 0);
        observe(&mut s, 1, "a", 10_000, 10_000, 10_000);
        observe(&mut s, 1, "a", 10_000, 150_000, 20_000);
        observe(&mut s, 1, "a", 10_000, 1_000, 90_000);
        observe(&mut s, 1, "a", 30_000, 21_000, 110_000);
        assert_eq!(s.summary(110_000).unwrap()["listened_ms"], 30_000);
        observe(&mut s, 2, "a", 30_000, 0, 111_000);
        observe(&mut s, 2, "a", 60_000, 30_000, 141_000);
        let report = s.summary(141_000).unwrap();
        assert_eq!(report["play_count"], 2);
        assert_eq!(report["obsessions"][0]["id"], "a");
        assert_eq!(report["obsessions"][0]["plays"], 1);
    }
    #[test]
    fn three_manual_early_skips_are_required_and_full_play_resets_the_streak() {
        let mut s = store();
        let mut elapsed = 0;
        for generation in 1..=3 {
            observe(&mut s, generation, "a", elapsed, 0, elapsed as i64);
            elapsed += 14_999;
            observe(&mut s, generation, "a", elapsed, 14_999, elapsed as i64);
            s.active.as_mut().unwrap().skipped = true;
        }
        observe(&mut s, 4, "a", elapsed, 0, elapsed as i64 + 1);
        let report = s.summary(elapsed as i64 + 1).unwrap();
        assert_eq!(report["early_skips"], 3);
        assert_eq!(report["instant_skips"][0]["id"], "a");
        elapsed += 30_000;
        observe(&mut s, 4, "a", elapsed, 30_000, elapsed as i64);
        observe(&mut s, 5, "b", elapsed, 0, elapsed as i64 + 1);
        assert!(s.summary(elapsed as i64 + 1).unwrap()["instant_skips"]
            .as_array()
            .unwrap()
            .is_empty());
    }
    #[test]
    fn natural_short_track_and_fifteen_second_skip_are_not_early_skips() {
        let mut s = store();
        observe(&mut s, 1, "a", 0, 0, 0);
        observe(&mut s, 1, "a", 5_000, 5_000, 5_000);
        observe(&mut s, 2, "b", 5_000, 0, 5_001);
        observe(&mut s, 2, "b", 20_000, 15_000, 20_001);
        s.active.as_mut().unwrap().skipped = true;
        observe(&mut s, 3, "c", 20_000, 0, 20_002);
        assert_eq!(s.summary(20_002).unwrap()["early_skips"], 0);
    }
    #[test]
    fn late_skip_marker_targets_the_finished_play_without_marking_the_new_song() {
        let mut s = store();
        observe(&mut s, 1, "a", 0, 0, 0);
        observe(&mut s, 1, "a", 1_000, 1_000, 1_000);
        observe(&mut s, 2, "b", 1_000, 0, 1_001);
        observe(&mut s, 2, "b", 2_000, 1_000, 2_001);
        s.skip(1).unwrap();
        observe(&mut s, 3, "c", 2_000, 0, 2_002);
        let report = s.summary(2_002).unwrap();
        assert_eq!(report["early_skips"], 1);
        let skipped: String =
            s.db.query_row(
                "SELECT track_id FROM listening_plays WHERE early_skip=1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(skipped, "a");
    }
    #[test]
    fn inactivity_splits_sessions_and_snapshots_preserve_audio_without_library_paths() {
        let mut s = store();
        let first=audio_snapshot(&json!({"version":1,"queue":["a"],"current":0,"position":30_000,"processing":{"enabled":true},"mix":{"duration":12},"metadata":{"a":{"path":"secret"}},"favorites":["a"]})).unwrap();
        s.snapshot(first.clone()).unwrap();
        observe(&mut s, 1, "a", 0, 0, 0);
        observe(&mut s, 1, "a", 30_000, 30_000, 30_000);
        let report = s.summary(30_000).unwrap();
        let first_id = report["sessions"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(s.session(&first_id).unwrap(), first);
        observe(&mut s, 1, "a", 30_100, 30_100, 30_000 + SESSION_GAP_MS);
        s.snapshot(
            audio_snapshot(&json!({"version":1,"queue":["b"],"processing":{"enabled":false}}))
                .unwrap(),
        )
        .unwrap();
        let report = s.summary(30_000 + SESSION_GAP_MS).unwrap();
        assert_eq!(report["sessions"].as_array().unwrap().len(), 2);
        assert_eq!(s.session(&first_id).unwrap(), first);
        assert_eq!(report["hours"].as_array().unwrap().len(), 24);
        assert!(s.session("missing").is_err());
    }
    #[test]
    fn next_track_snapshot_keeps_its_cursor_when_the_previous_play_finishes() {
        let mut s = store();
        observe(&mut s, 1, "a", 0, 0, 0);
        observe(&mut s, 1, "a", 30_000, 30_000, 30_000);
        let next=audio_snapshot(&json!({"version":1,"queue":["a","b","a"],"current":1,"position":1234,"processing":{"enabled":true},"mix":{"enabled":true}})).unwrap();
        s.snapshot(next.clone()).unwrap();
        observe(&mut s, 2, "b", 30_000, 1234, 30_001);
        let id = s.summary(30_001).unwrap()["sessions"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(s.session(&id).unwrap(), next);
    }
    #[test]
    fn duplicate_queue_entries_keep_the_exact_selected_index() {
        let mut s = store();
        s.snapshot(
            audio_snapshot(&json!({"version":1,"queue":["a","b","a"],"current":2,"position":0}))
                .unwrap(),
        )
        .unwrap();
        observe(&mut s, 1, "a", 0, 0, 0);
        observe(&mut s, 1, "a", 30_000, 30_000, 30_000);
        let report = s.summary(30_000).unwrap();
        let id = report["sessions"][0]["id"].as_str().unwrap();
        let snapshot = s.session(id).unwrap();
        assert_eq!(snapshot["current"], 2);
        assert_eq!(snapshot["position"], 30_000);
    }
    #[test]
    fn consumed_overlap_qualifies_the_incoming_track_without_double_counting_wall_time() {
        let mut s = store();
        observe(&mut s, 1, "a", 0, 0, 0);
        observe(&mut s, 1, "a", 12_000, 180_000, 12_000);
        for (consumed, position, now) in [(12_000, 12_000, 12_001), (30_000, 30_000, 30_001)] {
            observe_overlap(&mut s, 2, "b", consumed, position, now, 12_000);
        }
        let report = s.summary(30_001).unwrap();
        assert_eq!(report["play_count"], 1);
        assert_eq!(report["top_tracks"][0]["id"], "b");
        assert_eq!(report["top_tracks"][0]["listened_ms"], 30_000);
        assert_eq!(report["listened_ms"], 30_000);
        assert_eq!(report["sessions"][0]["listened_ms"], 30_000);
        assert_eq!(
            report["hours"]
                .as_array()
                .unwrap()
                .iter()
                .map(|hour| hour["listened_ms"].as_i64().unwrap())
                .sum::<i64>(),
            30_000
        );
        // A later session of the same paused generation must not reuse the old intro credit.
        observe_overlap(
            &mut s,
            2,
            "b",
            31_000,
            31_000,
            30_001 + SESSION_GAP_MS,
            12_000,
        );
        assert_eq!(s.active.as_ref().unwrap().overlap_frames, 0);
    }
    #[test]
    fn early_skip_threshold_includes_the_intro_actually_heard_during_overlap() {
        for (normal_ms, early_skips) in [(2999, 1), (3000, 0)] {
            let mut s = store();
            observe_overlap(&mut s, 1, "a", 0, 12_000, 0, 12_000);
            observe_overlap(
                &mut s,
                1,
                "a",
                normal_ms,
                12_000 + normal_ms,
                normal_ms as i64,
                12_000,
            );
            s.skip(1).unwrap();
            observe(&mut s, 2, "b", normal_ms, 0, normal_ms as i64 + 1);
            assert_eq!(
                s.summary(normal_ms as i64 + 1).unwrap()["early_skips"],
                early_skips
            );
        }
    }
    #[test]
    fn overlap_schema_upgrade_keeps_existing_plays_and_is_idempotent() {
        let db = Connection::open_in_memory().unwrap();
        schema(&db).unwrap();
        db.execute("ALTER TABLE listening_plays DROP COLUMN overlap_ms", [])
            .unwrap();
        db.execute("INSERT INTO listening_sessions(id,started_at,last_active_at) VALUES('session',0,30000)",[]).unwrap();
        db.execute("INSERT INTO listening_plays(id,session_id,track_id,title,artist,album,duration_ms,started_at,last_heard_at,listened_ms,outcome) VALUES('play','session','a','Title','Artist','Album',180000,0,30000,30000,'completed')",[]).unwrap();
        schema(&db).unwrap();
        schema(&db).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT listened_ms,overlap_ms FROM listening_plays WHERE id='play'",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            )
            .unwrap(),
            (30_000, 0)
        );
    }
    #[test]
    fn ghost_favorites_require_five_plays_and_ninety_days_of_real_inactivity() {
        let mut s = store();
        let mut consumed = 0;
        for generation in 1..=5 {
            observe(&mut s, generation, "a", consumed, 0, consumed as i64);
            consumed += 30_000;
            observe(&mut s, generation, "a", consumed, 30_000, consumed as i64);
        }
        observe(&mut s, 6, "b", consumed, 0, consumed as i64 + 1);
        let later = consumed as i64 + 90 * 24 * 60 * 60 * 1000 + 1;
        assert_eq!(s.summary(later).unwrap()["ghost_favorites"][0]["id"], "a");
        observe(&mut s, 7, "a", consumed, 0, later);
        observe(&mut s, 7, "a", consumed + 100, 100, later + 100);
        assert!(s.summary(later + 100).unwrap()["ghost_favorites"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    #[ignore = "explicit 20,000-play query benchmark; writes verification artifact"]
    fn history_summary_workload() {
        let mut store=store();let now=now_ms();
        let tx=store.db.transaction().unwrap();
        tx.execute_batch("CREATE TEMP TABLE fixture_n(n INTEGER);
            INSERT INTO fixture_n WITH RECURSIVE numbers(n) AS (SELECT 0 UNION ALL SELECT n+1 FROM numbers WHERE n<19999) SELECT n FROM numbers;").unwrap();
        tx.execute("INSERT INTO listening_sessions(id,started_at,last_active_at) SELECT 'session-'||(n/40),MIN(?1-(20000-n)*180000),MAX(?1-(20000-n)*180000) FROM fixture_n GROUP BY n/40",[now]).unwrap();
        tx.execute("INSERT INTO listening_plays(id,session_id,track_id,title,artist,album,duration_ms,started_at,last_heard_at,listened_ms,ended_at,outcome,early_skip)
            SELECT 'play-'||n,'session-'||(n/40),'track-'||(n%1000),'Track '||(n%1000),'Artist '||(n%40),'Album '||(n%200),180000,?1-(20000-n)*180000,?1-(20000-n)*180000+120000,CASE WHEN n%11=0 THEN 6000 ELSE 120000 END,?1-(20000-n)*180000+120000,'finished',n%11=0 FROM fixture_n",[now]).unwrap();
        tx.execute_batch("INSERT INTO listening_hours SELECT 'play-'||n,n%24,CASE WHEN n%11=0 THEN 288000 ELSE 5760000 END FROM fixture_n; DROP TABLE fixture_n;").unwrap();
        tx.commit().unwrap();
        let mut samples=Vec::new();
        for _ in 0..6 {let started=std::time::Instant::now();let summary=store.summary(now).unwrap();samples.push(started.elapsed().as_secs_f64()*1000.);assert!(summary["play_count"].as_i64().unwrap()>18000);}
        let artifact=json!({"plays":20000,"tracks":1000,"artists":40,"sessions":500,"storage":"SQLite in-memory, same schema and queries","build":if cfg!(debug_assertions){"debug"}else{"release"},"preference_model":"other-track-prior-v2","summary_ms":samples,"target_ms":15});
        let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(if cfg!(debug_assertions){"../verification/history-debug-benchmark.json"}else{"../verification/history-release-benchmark.json"});
        std::fs::write(&path,serde_json::to_vec_pretty(&artifact).unwrap()).unwrap();
        println!("{}",artifact);
    }
}

fn preference_score(positive:u64,negative:u64,total_positive:u64,total_negative:u64)->f64{
    // Pool other tracks only, so a track's feedback is not counted twice in its prior.
    let other_positive=total_positive.saturating_sub(positive) as f64;
    let other_negative=total_negative.saturating_sub(negative) as f64;
    let prior=(other_positive+2.0)/(other_positive+other_negative+4.0);
    (positive as f64+4.0*prior)/(positive as f64+negative as f64+4.0)
}
#[cfg(test)]
mod preference_tests{use super::*;#[test]fn learns_from_feedback_and_shrinks_sparse_history(){
    assert_eq!(preference_score(0,0,0,0),0.5);
    assert!(preference_score(8,0,8,0)>preference_score(3,0,3,0));
    assert!(preference_score(3,6,3,6)<0.5);assert_eq!(preference_score(4,4,4,4),0.5);
    assert_eq!(preference_score(3,0,3,0),5.0/7.0);
    assert!(preference_score(3,0,23,0)>preference_score(3,0,3,0));
    assert!(preference_score(3,0,3,20)<preference_score(3,0,3,0));
}}
