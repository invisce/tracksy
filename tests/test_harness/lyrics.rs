use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsSyncType {
    Syllable,
    Line,
    Plain,
    Instrumental,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LrclibResponse {
    pub id: Option<u64>,
    #[serde(rename = "trackName")]
    pub track_name: Option<String>,
    #[serde(rename = "artistName")]
    pub artist_name: Option<String>,
    #[serde(rename = "albumName")]
    pub album_name: Option<String>,
    pub duration: Option<f64>,
    pub instrumental: Option<bool>,
    #[serde(rename = "plainLyrics")]
    pub plain_lyrics: Option<String>,
    #[serde(rename = "syncedLyrics")]
    pub synced_lyrics: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedSyllable {
    pub syllable_index: usize,
    pub start_ms: u32,
    pub end_ms: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedLine {
    pub line_index: usize,
    pub start_ms: u32,
    pub end_ms: u32,
    pub raw_text: String,
    pub syllables: Vec<ParsedSyllable>,
    pub is_instrumental_gap_before: bool,
    pub gap_duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedLyrics {
    pub track_id: String,
    pub sync_type: LyricsSyncType,
    pub offset_ms: i32,
    pub lines: Vec<ParsedLine>,
}

/// Helper to parse timestamp strings in format `mm:ss.xx` or `mm:ss.xxx` into milliseconds
pub fn parse_timestamp_ms(s: &str) -> Option<u32> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let minutes: u32 = parts[0].trim().parse().ok()?;
    let sec_parts: Vec<&str> = parts[1].split('.').collect();
    if sec_parts.len() != 2 {
        return None;
    }
    let seconds: u32 = sec_parts[0].trim().parse().ok()?;
    let frac_str = sec_parts[1].trim();
    let frac_ms: u32 = match frac_str.len() {
        1 => frac_str.parse::<u32>().ok()? * 100,
        2 => frac_str.parse::<u32>().ok()? * 10,
        3 => frac_str.parse::<u32>().ok()?,
        _ => frac_str[..3].parse::<u32>().ok()?,
    };

    Some(minutes * 60_000 + seconds * 1_000 + frac_ms)
}

/// Parses an LRC document string into a formal AST representation
pub fn parse_lrc(track_id: &str, lrc_text: &str) -> ParsedLyrics {
    let mut offset_ms = 0i32;
    let mut raw_lines = Vec::new();
    let mut has_syllables = false;
    let mut is_pure_instrumental = false;

    for line in lrc_text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        // Header tags: [offset:+150], [ti:Title]
        if line.starts_with("[offset:") && line.ends_with(']') {
            let val = &line[8..line.len() - 1];
            if let Ok(off) = val.parse::<i32>() {
                offset_ms = off;
            }
            continue;
        }

        if line.to_lowercase().contains("[instrumental]") {
            is_pure_instrumental = true;
        }

        // Line timestamp: [mm:ss.xx]
        if line.starts_with('[') {
            if let Some(close_bracket) = line.find(']') {
                let time_str = &line[1..close_bracket];
                if let Some(ts_ms) = parse_timestamp_ms(time_str) {
                    let content = line[close_bracket + 1..].trim();
                    let adjusted_ts = (ts_ms as i32 + offset_ms).max(0) as u32;
                    raw_lines.push((adjusted_ts, content.to_string()));
                    if content.contains('<') && content.contains('>') {
                        has_syllables = true;
                    }
                }
            }
        }
    }

    if raw_lines.is_empty() {
        let sync_type = if is_pure_instrumental {
            LyricsSyncType::Instrumental
        } else if !lrc_text.trim().is_empty() {
            LyricsSyncType::Plain
        } else {
            LyricsSyncType::None
        };
        return ParsedLyrics {
            track_id: track_id.to_string(),
            sync_type,
            offset_ms,
            lines: Vec::new(),
        };
    }

    // Sort lines by start time
    raw_lines.sort_by_key(|&(ts, _)| ts);

    let mut parsed_lines = Vec::new();
    let total_lines = raw_lines.len();

    for i in 0..total_lines {
        let (start_ms, content) = &raw_lines[i];
        let end_ms = if i + 1 < total_lines {
            raw_lines[i + 1].0
        } else {
            *start_ms + 4000 // default 4s for last line
        };

        // Check instrumental gap before this line (gap >= 5000ms from previous line end)
        let (is_instrumental_gap_before, gap_duration_ms) = if i > 0 {
            let prev_start = raw_lines[i - 1].0;
            let assumed_prev_end = prev_start + 2500;
            if *start_ms > assumed_prev_end && (*start_ms - assumed_prev_end) >= 5000 {
                (true, *start_ms - assumed_prev_end)
            } else {
                (false, 0)
            }
        } else if *start_ms >= 5000 {
            (true, *start_ms)
        } else {
            (false, 0)
        };

        // Parse syllables if present
        let mut syllables = Vec::new();
        if content.contains('<') && content.contains('>') {
            let mut cursor = 0;
            let mut syl_idx = 0;
            let chars: Vec<char> = content.chars().collect();

            while cursor < chars.len() {
                if chars[cursor] == '<' {
                    let start_tag = cursor + 1;
                    if let Some(end_tag) = chars[start_tag..].iter().position(|&c| c == '>') {
                        let tag_str: String = chars[start_tag..start_tag + end_tag].iter().collect();
                        if let Some(syl_start) = parse_timestamp_ms(&tag_str) {
                            let text_start = start_tag + end_tag + 1;
                            let next_tag = chars[text_start..].iter().position(|&c| c == '<');
                            let text_end = match next_tag {
                                Some(pos) => text_start + pos,
                                None => chars.len(),
                            };
                            let word_text: String = chars[text_start..text_end].iter().collect();

                            syllables.push(ParsedSyllable {
                                syllable_index: syl_idx,
                                start_ms: (syl_start as i32 + offset_ms).max(0) as u32,
                                end_ms: 0, // will compute below
                                text: word_text.trim().to_string(),
                            });
                            syl_idx += 1;
                            cursor = text_end;
                            continue;
                        }
                    }
                }
                cursor += 1;
            }

            // Fill syllable end times
            let syl_count = syllables.len();
            for s in 0..syl_count {
                if s + 1 < syl_count {
                    syllables[s].end_ms = syllables[s + 1].start_ms;
                } else {
                    syllables[s].end_ms = end_ms;
                }
            }
        } else {
            // Synthetic word pacing for standard line-synced lyrics
            let words: Vec<&str> = content.split_whitespace().collect();
            if !words.is_empty() {
                let total_weights: usize = words.iter().map(|w| w.chars().count().max(1)).sum();
                let line_duration = end_ms.saturating_sub(*start_ms);
                let mut current_word_start = *start_ms;

                for (idx, word) in words.iter().enumerate() {
                    let weight = word.chars().count().max(1);
                    let word_duration = (line_duration as f64 * (weight as f64 / total_weights as f64)) as u32;
                    let word_end = if idx == words.len() - 1 {
                        end_ms
                    } else {
                        current_word_start + word_duration
                    };

                    syllables.push(ParsedSyllable {
                        syllable_index: idx,
                        start_ms: current_word_start,
                        end_ms: word_end,
                        text: word.to_string(),
                    });
                    current_word_start = word_end;
                }
            }
        }

        parsed_lines.push(ParsedLine {
            line_index: i,
            start_ms: *start_ms,
            end_ms,
            raw_text: content.clone(),
            syllables,
            is_instrumental_gap_before,
            gap_duration_ms,
        });
    }

    let sync_type = if has_syllables {
        LyricsSyncType::Syllable
    } else {
        LyricsSyncType::Line
    };

    ParsedLyrics {
        track_id: track_id.to_string(),
        sync_type,
        offset_ms,
        lines: parsed_lines,
    }
}

/// Clock anchor event emitted by the audio backend to synchronize UI
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClockAnchorEvent {
    pub track_id: String,
    pub state: String, // "playing" | "paused" | "stopped"
    pub anchor_position_ms: u64,
    pub anchor_epoch_ms: u64,
    pub playback_rate: f32,
    pub duration_ms: u64,
}

/// Client-side clock interpolator simulating `lyricsClock.svelte.ts`
pub struct LyricsClockClient {
    anchor_position_ms: u64,
    anchor_epoch_ms: u64,
    is_playing: bool,
    playback_rate: f32,
    drift_offset_ms: f32,
}

impl LyricsClockClient {
    pub fn new() -> Self {
        Self {
            anchor_position_ms: 0,
            anchor_epoch_ms: 0,
            is_playing: false,
            playback_rate: 1.0,
            drift_offset_ms: 0.0,
        }
    }

    pub fn handle_anchor_update(&mut self, event: &ClockAnchorEvent, current_time_ms: u64) {
        self.anchor_position_ms = event.anchor_position_ms;
        self.anchor_epoch_ms = current_time_ms;
        self.is_playing = event.state == "playing";
        self.playback_rate = event.playback_rate;
        self.drift_offset_ms = 0.0;
    }

    pub fn current_position_ms(&self, current_time_ms: u64) -> u64 {
        if !self.is_playing {
            return self.anchor_position_ms;
        }
        let elapsed = (current_time_ms.saturating_sub(self.anchor_epoch_ms) as f32) * self.playback_rate;
        let pos = (self.anchor_position_ms as f32 + elapsed + self.drift_offset_ms).max(0.0);
        pos as u64
    }

    pub fn handle_heartbeat(&mut self, event: &ClockAnchorEvent, current_time_ms: u64) {
        if !self.is_playing {
            return;
        }
        let estimated = self.current_position_ms(current_time_ms) as f32;
        let actual = event.anchor_position_ms as f32;
        let error = actual - estimated;

        // If drift exceeds 50ms, gently slew with 0.25 factor
        if error.abs() > 50.0 {
            self.drift_offset_ms += error * 0.25;
        }
    }

    /// Binary search to find current active lyric line in O(log N)
    pub fn find_active_line_index<'a>(&self, lines: &'a [ParsedLine], current_pos_ms: u32) -> Option<usize> {
        if lines.is_empty() {
            return None;
        }

        let mut low = 0;
        let mut high = lines.len() - 1;

        while low <= high {
            let mid = (low + high) / 2;
            let line = &lines[mid];

            if current_pos_ms >= line.start_ms && current_pos_ms < line.end_ms {
                return Some(mid);
            } else if current_pos_ms < line.start_ms {
                if mid == 0 {
                    break;
                }
                high = mid - 1;
            } else {
                low = mid + 1;
            }
        }

        // If after last line
        if current_pos_ms >= lines.last().unwrap().start_ms {
            return Some(lines.len() - 1);
        }

        None
    }
}
