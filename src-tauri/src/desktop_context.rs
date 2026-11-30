use lofty::{
    file::TaggedFileExt,
    id3::v2::{Frame, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame, TimestampFormat},
    tag::{ItemKey, TagType},
};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path, sync::Mutex};

const LIMIT: usize = 500_000;
pub fn load(
    id: &str,
    path: &Path,
    art: Option<&Path>,
    db: &Mutex<Connection>,
) -> Result<Value, String> {
    let stamp = |p: &Path| {
        p.metadata().ok().map(|m| {
            (
                m.len(),
                m.modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|t| t.as_nanos())
                    .unwrap_or(0),
            )
        })
    };
    let key = format!("local:{id}:{:?}:{:?}", stamp(path), art.and_then(stamp));
    if let Ok(db) = db.lock() {
        if let Ok(Some(hit)) = super::lyrics::get(&db, &key) {
            return Ok(hit);
        }
    }
    let file = lofty::probe::Probe::open(path).map_err(|e|e.to_string())?
        .options(lofty::config::ParseOptions::new().read_cover_art(false))
        .read().map_err(|e|e.to_string())?;
    let mut embedded = None;
    for tag in file.tags() {
        if tag.tag_type() == TagType::Id3v2 {
            let id3: Id3v2Tag = tag.clone().into();
            for frame in &id3 {
                if let Frame::Binary(raw) = frame {
                    if raw.id().as_str() == "SYLT" && raw.data.len() <= LIMIT {
                        if let Ok(text) = SynchronizedTextFrame::parse(&raw.data, raw.flags()) {
                            if text.content_type == SyncTextContentType::Lyrics {
                                embedded = sync_record(text);
                            }
                        }
                    }
                }
            }
        }
        if embedded.is_some() {
            break;
        }
    }
    if embedded.is_none() {
        for tag in file.tags() {
            if let Some(text) = tag
                .get_strings(&ItemKey::Lyrics)
                .find(|t| !t.trim().is_empty() && t.len() <= LIMIT)
            {
                embedded = Some(json!({"syncedLyrics":text,"plainLyrics":text}));
                break;
            }
        }
    }
    let palette = art
        .and_then(|p| image::open(p).ok())
        .map(|image| cover_palette(&image));
    let result = json!({"instrumental":false,"lyrics":embedded,"palette":palette});
    if let Ok(db) = db.lock() {
        let _ = super::lyrics::put(&db, &key, &result);
    }
    Ok(result)
}

fn sync_record(text: SynchronizedTextFrame<'_>) -> Option<Value> {
    let mut plain = String::new();
    let mut lrc = String::new();
    let mut line_start = true;
    for (ms, text) in text.content {
        if ms > 86_400_000 {
            continue;
        }
        plain.push_str(&text);
        let timestamp = format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000);
        for part in text.split_inclusive('\n') {
            let words = part.trim_end_matches(['\r', '\n']);
            if !words.is_empty() {
                if line_start {
                    lrc.push_str(&format!("[{timestamp}]"));
                    line_start = false;
                }
                lrc.push_str(&format!("<{timestamp}>{words}"));
            }
            if part.ends_with('\n') {
                lrc.push('\n');
                line_start = true;
            }
        }
        if plain.len() > LIMIT || lrc.len() > LIMIT {
            return None;
        }
    }
    if plain.trim().is_empty() {
        return None;
    }
    Some(
        json!({"plainLyrics":plain,"syncedLyrics":if text.timestamp_format==TimestampFormat::MS{Some(lrc)}else{None}}),
    )
}

/// Keep actual cover hues; neutral covers produce a neutral halo.
pub fn cover_palette(image: &image::DynamicImage) -> [[u8; 3]; 2] {
    let mut buckets: HashMap<[u8; 3], (u32, [u32; 3])> = HashMap::new();
    let sample=if image.width()>48 || image.height()>48 { image.thumbnail(48,48) } else { image.clone() };
    for pixel in sample.to_rgba8().pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        let light = (u32::from(r) * 2126 + u32::from(g) * 7152 + u32::from(b) * 722) / 10000;
        if !(20..=235).contains(&light) {
            continue;
        }
        let entry = buckets.entry([r / 24, g / 24, b / 24]).or_default();
        entry.0 += 1;
        for (i, v) in [r, g, b].iter().enumerate() {
            entry.1[i] += u32::from(*v);
        }
    }
    let mut colors: Vec<_> = buckets
        .into_iter()
        .map(|(key, (count, sum))| {
            let color = sum.map(|n| (n / count) as u8);
            let chroma = *color.iter().max().unwrap() as f32 - *color.iter().min().unwrap() as f32;
            (color, count as f32 * (0.35 + chroma / 255.0), key)
        })
        .collect();
    colors.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.2.cmp(&b.2)));
    let first = colors.first().map(|c| c.0).unwrap_or([145, 145, 150]);
    let second = colors
        .iter()
        .find(|c| {
            c.0.iter()
                .zip(first)
                .map(|(a, b)| (*a as i32 - b as i32).pow(2))
                .sum::<i32>()
                > 70 * 70
        })
        .map(|c| c.0)
        .unwrap_or(first);
    [first, second]
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::{
        file::AudioFile,
        id3::v2::{BinaryFrame, FrameId},
        tag::{Tag, TagExt},
        TextEncoding,
    };
    #[test]
    fn embedded_tags_win_and_file_changes_invalidate_the_context_cache() {
        let root = std::env::temp_dir().join(format!("tracksy-context-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Mutex::new(Connection::open_in_memory().unwrap());
        super::super::lyrics::schema(&db.lock().unwrap()).unwrap();
        for ext in ["wav", "flac", "mp3"] {
            let fixture = if ext == "wav" {
                "audio/sample_valid.wav".to_string()
            } else {
                format!("metadata/taggable.{ext}")
            };
            let path = root.join(format!("song.{ext}"));
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../tests/fixtures")
                    .join(fixture),
                &path,
            )
            .unwrap();
            let mut file = lofty::read_from_path(&path).unwrap();
            let kind = file.primary_tag_type();
            file.insert_tag(Tag::new(kind));
            file.primary_tag_mut().unwrap().insert_text(
                ItemKey::Lyrics,
                "[00:01.000]Local words\n[00:04.000]Another line".into(),
            );
            file.save_to_path(&path, lofty::config::WriteOptions::default())
                .unwrap();
            let first = load(ext, &path, None, &db).unwrap();
            assert!(first["lyrics"]["syncedLyrics"]
                .as_str()
                .unwrap()
                .contains("Local words"));
            let mut file = lofty::read_from_path(&path).unwrap();
            file.primary_tag_mut()
                .unwrap()
                .insert_text(ItemKey::Lyrics, "Changed embedded words".into());
            file.save_to_path(&path, lofty::config::WriteOptions::default())
                .unwrap();
            assert_eq!(
                load(ext, &path, None, &db).unwrap()["lyrics"]["plainLyrics"],
                "Changed embedded words"
            );
        }
        let path = root.join("sylt.mp3");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/metadata/taggable.mp3"),
            &path,
        )
        .unwrap();
        let sylt = SynchronizedTextFrame::new(
            TextEncoding::UTF8,
            *b"eng",
            TimestampFormat::MS,
            SyncTextContentType::Lyrics,
            None,
            vec![
                (1000, "Hello ".into()),
                (1500, "world\n".into()),
                (3000, "Next line".into()),
            ],
        );
        let mut tag = Id3v2Tag::default();
        tag.insert(Frame::Binary(BinaryFrame::new(
            FrameId::Valid("SYLT".into()),
            sylt.as_bytes().unwrap(),
        )));
        tag.save_to_path(&path, lofty::config::WriteOptions::default())
            .unwrap();
        let read = load("sylt", &path, None, &db).unwrap();
        assert!(read["lyrics"]["syncedLyrics"]
            .as_str()
            .unwrap()
            .contains("<00:01.500>world"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn palette_follows_cover_pixels_instead_of_a_fixed_color_pair() {
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(48, 48, |x, _| {
            image::Rgb(if x < 30 {
                [170, 50, 180]
            } else {
                [70, 190, 80]
            })
        }));
        let palette = cover_palette(&image);
        assert!(palette[0][0] > palette[0][1] * 2);
        assert!(palette[1][1] > palette[1][0] * 2);
        let neutral = cover_palette(&image::DynamicImage::ImageRgb8(
            image::RgbImage::from_pixel(5, 5, image::Rgb([80, 80, 80])),
        ));
        assert_eq!(neutral, [[80; 3]; 2]);
    }
}
