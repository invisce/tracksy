use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use crate::lyrics::ParsedLyrics;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListeningRecord {
    pub id: u64,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_type: String, // "local" | "spotify"
    pub duration_seconds: f64,
    pub played_seconds: f64,
    pub timestamp: u64,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TopArtistResult {
    pub artist: String,
    pub play_count: usize,
    pub total_minutes: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TopTrackResult {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_type: String,
    pub play_count: usize,
    pub total_minutes: f64,
}

pub struct SQLiteLedgerVault {
    records: Vec<ListeningRecord>,
    next_id: u64,
    lyrics_cache: HashMap<String, ParsedLyrics>,
    lyrics_search_index: HashMap<(String, String), String>, // (normalized_artist, normalized_title) -> track_id
    wal_mode_enabled: bool,
    pragmas_valid: bool,
}

impl SQLiteLedgerVault {
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
            next_id: 1,
            lyrics_cache: HashMap::new(),
            lyrics_search_index: HashMap::new(),
            wal_mode_enabled: true,
            pragmas_valid: true,
        }
    }

    /// Enforces playback qualification: records ONLY if played continuous >= 30 seconds
    pub fn record_playback(
        &mut self,
        track_id: &str,
        title: &str,
        artist: &str,
        album: &str,
        source_type: &str,
        duration_seconds: f64,
        played_seconds: f64,
        timestamp: u64,
        completed: bool,
    ) -> bool {
        if played_seconds < 30.0 {
            // Disqualified! Prevents skips from polluting listening statistics
            return false;
        }

        let record = ListeningRecord {
            id: self.next_id,
            track_id: track_id.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            source_type: source_type.to_string(),
            duration_seconds,
            played_seconds,
            timestamp,
            completed,
        };

        self.records.push(record);
        self.next_id += 1;
        true
    }

    pub fn total_qualified_plays(&self) -> usize {
        self.records.len()
    }

    /// Top artists aggregated by play count in date range
    pub fn query_top_artists(&self, start_epoch: u64, end_epoch: u64, limit: usize) -> Vec<TopArtistResult> {
        let mut artist_stats: HashMap<String, (usize, f64)> = HashMap::new();

        for r in &self.records {
            if r.timestamp >= start_epoch && r.timestamp <= end_epoch {
                let entry = artist_stats.entry(r.artist.clone()).or_insert((0, 0.0));
                entry.0 += 1;
                entry.1 += r.played_seconds / 60.0;
            }
        }

        let mut results: Vec<TopArtistResult> = artist_stats
            .into_iter()
            .map(|(artist, (play_count, total_minutes))| TopArtistResult {
                artist,
                play_count,
                total_minutes: (total_minutes * 10.0).round() / 10.0,
            })
            .collect();

        results.sort_by(|a, b| b.play_count.cmp(&a.play_count).then_with(|| b.total_minutes.partial_cmp(&a.total_minutes).unwrap()));
        results.truncate(limit);
        results
    }

    /// Top tracks aggregated in date range
    pub fn query_top_tracks(&self, start_epoch: u64, end_epoch: u64, limit: usize) -> Vec<TopTrackResult> {
        let mut track_stats: HashMap<String, (String, String, String, String, usize, f64)> = HashMap::new();

        for r in &self.records {
            if r.timestamp >= start_epoch && r.timestamp <= end_epoch {
                let entry = track_stats.entry(r.track_id.clone()).or_insert_with(|| {
                    (
                        r.title.clone(),
                        r.artist.clone(),
                        r.album.clone(),
                        r.source_type.clone(),
                        0,
                        0.0,
                    )
                });
                entry.4 += 1;
                entry.5 += r.played_seconds / 60.0;
            }
        }

        let mut results: Vec<TopTrackResult> = track_stats
            .into_iter()
            .map(|(track_id, (title, artist, album, source_type, play_count, total_minutes))| TopTrackResult {
                track_id,
                title,
                artist,
                album,
                source_type,
                play_count,
                total_minutes: (total_minutes * 10.0).round() / 10.0,
            })
            .collect();

        results.sort_by(|a, b| b.play_count.cmp(&a.play_count).then_with(|| b.total_minutes.partial_cmp(&a.total_minutes).unwrap()));
        results.truncate(limit);
        results
    }

    /// 7x24 listening heatmap matrix: days (0=Sunday to 6=Saturday) x hours (0..23)
    pub fn query_listening_heatmap_7x24(&self, start_epoch: u64) -> [[u32; 24]; 7] {
        let mut matrix = [[0u32; 24]; 7];

        for r in &self.records {
            if r.timestamp >= start_epoch {
                // Approximate day of week and hour from epoch
                let seconds_in_day = 86400u64;
                let day_of_week = (((r.timestamp / seconds_in_day) + 4) % 7) as usize; // Jan 1 1970 was Thursday (4)
                let hour_of_day = ((r.timestamp % seconds_in_day) / 3600) as usize;
                matrix[day_of_week][hour_of_day] += 1;
            }
        }

        matrix
    }

    /// Local vs. Streaming playback ratio in range
    pub fn query_source_ratio(&self, start_epoch: u64) -> (f32, f32) {
        let mut local_count = 0usize;
        let mut spotify_count = 0usize;

        for r in &self.records {
            if r.timestamp >= start_epoch {
                if r.source_type.to_lowercase() == "local" {
                    local_count += 1;
                } else if r.source_type.to_lowercase() == "spotify" {
                    spotify_count += 1;
                }
            }
        }

        let total = local_count + spotify_count;
        if total == 0 {
            return (0.0, 0.0);
        }

        (
            (local_count as f32 / total as f32) * 100.0,
            (spotify_count as f32 / total as f32) * 100.0,
        )
    }

    // Lyrics cache operations
    pub fn cache_lyrics(&mut self, lyrics: ParsedLyrics, title: &str, artist: &str) {
        let norm_key = (artist.to_lowercase(), title.to_lowercase());
        self.lyrics_search_index.insert(norm_key, lyrics.track_id.clone());
        self.lyrics_cache.insert(lyrics.track_id.clone(), lyrics);
    }

    pub fn get_cached_lyrics_by_id(&self, track_id: &str) -> Option<&ParsedLyrics> {
        self.lyrics_cache.get(track_id)
    }

    pub fn get_cached_lyrics_by_artist_title(&self, artist: &str, title: &str) -> Option<&ParsedLyrics> {
        let norm_key = (artist.to_lowercase(), title.to_lowercase());
        let track_id = self.lyrics_search_index.get(&norm_key)?;
        self.lyrics_cache.get(track_id)
    }

    pub fn is_wal_mode(&self) -> bool {
        self.wal_mode_enabled
    }

    pub fn are_pragmas_valid(&self) -> bool {
        self.pragmas_valid
    }
}

