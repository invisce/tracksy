//! Local file tags are written to a verified copy, then atomically replaced.
use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::Accessor,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
static WRITE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
#[derive(Clone, Default)]
#[cfg_attr(feature = "desktop", derive(serde::Deserialize))]
#[cfg_attr(feature = "desktop", serde(deny_unknown_fields))]
pub struct MetadataPatch {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}
impl MetadataPatch {
    pub fn validate(&self) -> Result<(), String> {
        for text in [&self.title, &self.artist, &self.album]
            .into_iter()
            .flatten()
        {
            if text.trim().is_empty() || text.chars().count() > 300 || text.contains('\0') {
                return Err("Use nonempty metadata fields of at most 300 characters".into());
            }
        }
        Ok(())
    }
}

fn files_equal(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let mut a = std::fs::File::open(a)?;
    let mut b = std::fs::File::open(b)?;
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let mut left = [0u8; 65536];
    let mut right = [0u8; 65536];
    loop {
        let n = a.read(&mut left)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] {
            return Ok(false);
        }
    }
}
pub fn write_tags(
    path: &Path,
    patch: &MetadataPatch,
    picture: Option<&[u8]>,
    root: &Path,
) -> Result<PathBuf, String> {
    patch.validate()?;
    let mut file = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    if file.primary_tag().is_none() {
        let kind = file.primary_tag_type();
        file.insert_tag(lofty::tag::Tag::new(kind));
    }
    let tag = file
        .primary_tag_mut()
        .ok_or("This format does not support editable tags")?;
    if let Some(v) = &patch.title {
        tag.set_title(v.clone());
    }
    if let Some(v) = &patch.artist {
        tag.set_artist(v.clone());
    }
    if let Some(v) = &patch.album {
        tag.set_album(v.clone());
    }
    if let Some(data) = picture {
        tag.set_picture(
            0,
            lofty::picture::Picture::new_unchecked(
                lofty::picture::PictureType::CoverFront,
                Some(lofty::picture::MimeType::Png),
                None,
                data.to_vec(),
            ),
        );
    }
    let token = format!(
        "{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos(),
        WRITE_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    );
    let temporary = path.with_file_name(format!(
        ".tracksy-{token}.{}",
        path.extension().unwrap_or_default().to_string_lossy()
    ));
    let leaf: String = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(100)
        .collect();
    let saved = root.join("tag-backups").join(format!("{token}-{leaf}"));
    std::fs::create_dir_all(root.join("tag-backups")).map_err(|e| e.to_string())?;
    std::fs::copy(path, &saved).map_err(|e| e.to_string())?;
    let result = (|| {
        std::fs::copy(path, &temporary).map_err(|e| e.to_string())?;
        file.save_to_path(&temporary, lofty::config::WriteOptions::default())
            .map_err(|e| e.to_string())?;
        let verified = lofty::read_from_path(&temporary).map_err(|e| e.to_string())?;
        let verify = verified
            .primary_tag()
            .or_else(|| verified.first_tag())
            .ok_or("Written tags could not be read back")?;
        if patch
            .title
            .as_ref()
            .is_some_and(|v| verify.title().as_deref() != Some(v.as_str()))
            || patch
                .artist
                .as_ref()
                .is_some_and(|v| verify.artist().as_deref() != Some(v.as_str()))
            || patch
                .album
                .as_ref()
                .is_some_and(|v| verify.album().as_deref() != Some(v.as_str()))
            || picture.is_some() && verify.pictures().is_empty()
        {
            return Err("Tag verification failed; original file was preserved".into());
        }
        if !files_equal(path, &saved).map_err(|e| e.to_string())? {
            return Err(
                "The audio file changed during editing; original file was preserved".into(),
            );
        }
        std::fs::rename(&temporary, path).map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    })();
    let _ = std::fs::remove_file(&temporary);
    result?;
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rewrites_tags_on_copies_and_keeps_exact_original_backups() {
        let root = std::env::temp_dir().join(format!(
            "tracksy-tags-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        for ext in ["wav", "flac", "mp3"] {
            let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
            let source = if ext == "wav" {
                fixtures.join("audio/sample_valid.wav")
            } else {
                fixtures.join(format!("metadata/taggable.{ext}"))
            };
            let dest = root.join(format!("test.{ext}"));
            std::fs::copy(&source, &dest).unwrap();
            let original = std::fs::read(&source).unwrap();
            let original_audio = lofty::read_from_path(&source).unwrap();
            let duration = original_audio.properties().duration();
            let rate = original_audio.properties().sample_rate();
            let patch = MetadataPatch {
                title: Some("A new title".into()),
                artist: Some("A new artist".into()),
                album: Some("A new album".into()),
            };
            let cover = std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/artwork/preview-covers.png"),
            )
            .unwrap();
            let backup = write_tags(&dest, &patch, Some(&cover), &root)
                .unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert_eq!(std::fs::read(backup).unwrap(), original);
            let file = lofty::read_from_path(dest).unwrap();
            assert_eq!(file.properties().duration(), duration);
            assert_eq!(file.properties().sample_rate(), rate);
            let tag = file.primary_tag().or_else(|| file.first_tag()).unwrap();
            assert_eq!(tag.title().as_deref(), Some("A new title"));
            assert_eq!(tag.artist().as_deref(), Some("A new artist"));
            assert_eq!(tag.album().as_deref(), Some("A new album"));
            assert_eq!(tag.pictures().first().unwrap().data(), cover.as_slice());
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rejects_invalid_fields_before_touching_files() {
        assert!(MetadataPatch {
            title: Some("".into()),
            ..MetadataPatch::default()
        }
        .validate()
        .is_err());
        assert!(MetadataPatch {
            album: Some("x".repeat(301)),
            ..MetadataPatch::default()
        }
        .validate()
        .is_err());
    }
}
