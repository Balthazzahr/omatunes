use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem};
use walkdir::WalkDir;

use super::models::Track;

const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "opus", "wav", "aac", "m4a", "wma", "aiff"];

const COVER_FILENAMES: &[&str] = &[
    "cover.jpg", "Cover.jpg",
    "cover.png", "Cover.png",
    "cover.webp", "Cover.webp",
    "folder.jpg", "Folder.jpg",
    "folder.png", "Folder.png",
];

/// Write like/rating metadata to an audio file using the unified generic tag API.
///
/// Writes RATING=100, xLIKE=1.
/// When `is_liked` is false, all of the above are removed.
/// Note: POPM is intentionally omitted (ID3v2 rejects `ItemValue::Text` for POPM).
pub fn write_like_status(path: &Path, is_liked: bool) -> Result<()> {
    write_like_status_atomic(path, is_liked)
}

/// Atomic variant: copy → save → rename (same dir, same FS).
/// Fixes corruption where save_to_path(&tmp) on an empty tmp would write tag-only file.
pub fn write_like_status_atomic(path: &Path, is_liked: bool) -> Result<()> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("mp3");
    let tmp = path.with_extension(format!("tmp.{}", ext));
    std::fs::copy(path, &tmp)?;
    let mut tagged_file = Probe::open(&tmp)?.read()?;

    if tagged_file.primary_tag_mut().is_none() {
        tagged_file.insert_tag(Tag::new(tagged_file.primary_tag_type()));
    }
    let tag = tagged_file.primary_tag_mut().unwrap();

    let rating_key = ItemKey::Unknown("RATING".to_string());
    let like_key = ItemKey::Unknown("xLIKE".to_string());
    tag.retain(|i| i.key() != &rating_key && i.key() != &like_key);

    if is_liked {
        tag.insert_unchecked(TagItem::new(
            ItemKey::Unknown("RATING".to_string()),
            ItemValue::Text("100".to_string()),
        ));
        tag.insert_unchecked(TagItem::new(
            ItemKey::Unknown("xLIKE".to_string()),
            ItemValue::Text("1".to_string()),
        ));
    }

    tagged_file.save_to_path(&tmp, WriteOptions::default())?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Scan `dir` recursively and return tracks sorted by album/number/title.
/// `cover_data` is always `None` — loaded on demand via `load_cover`.
pub fn scan_folder(dir: &Path) -> Vec<Track> {
    use rayon::prelude::*;

    let paths: Vec<PathBuf> = WalkDir::new(dir)
        .into_iter()
        .filter_entry(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|entry| entry.path().to_path_buf())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| AUDIO_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
                .unwrap_or(false)
        })
        .collect();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .ok();

    let mut pairs: Vec<(PathBuf, TrackInfo)> = if let Some(p) = pool {
        p.install(|| {
            paths
                .into_par_iter()
                .filter_map(|path| read_tags(&path).ok().map(|info| (path, info)))
                .collect()
        })
    } else {
        paths
            .into_par_iter()
            .filter_map(|path| read_tags(&path).ok().map(|info| (path, info)))
            .collect()
    };

    pairs.sort_by(|(_, a), (_, b)| {
        a.album.cmp(&b.album)
            .then(a.disc_number.cmp(&b.disc_number))
            .then(a.track_number.cmp(&b.track_number))
            .then(a.title.cmp(&b.title))
    });


    pairs.into_iter().enumerate().map(|(_i, (path, info))| {
        let play_count = crate::db::get(|db| db.play_counts.get(&path).copied().unwrap_or(0));
        Track {
            id: {
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                path.hash(&mut hasher);
                hasher.finish() as i64
            },
            path,
            title: info.title,
            artist: info.artist,
            album_artist: info.album_artist,
            album: info.album,
            album_id: 0,
            track_number: info.track_number,
            disc_number: info.disc_number,
            duration: Duration::from_millis(info.duration_ms),
            cover_data: None,
            genre: info.genre,
            year: info.year,
            play_count,
            liked: info.liked,
            date_played: None,
            lyrics: info.lyrics,
        }
    }).collect()
}

pub fn load_cache() -> Option<Vec<Track>> {
    let p = crate::paths::library_cache();
    if p.exists() {
        let content = std::fs::read_to_string(p).ok()?;
        serde_json::from_str(&content).ok()
    } else {
        None
    }
}

pub fn save_cache(tracks: &[Track]) {
    let p = crate::paths::library_cache();
    if let Ok(json) = serde_json::to_string(tracks) {
        std::fs::write(p, json).ok();
    }
}


pub fn downscale_cover(raw_bytes: &[u8], max_dim: u32) -> Vec<u8> {
    if raw_bytes.len() < 100_000 {
        return raw_bytes.to_vec();
    }
    if let Ok(img) = image::load_from_memory(raw_bytes) {
        if img.width() > max_dim || img.height() > max_dim {
            let resized = img.resize(max_dim, max_dim, image::imageops::FilterType::Triangle);
            let mut out = std::io::Cursor::new(Vec::new());
            if resized.write_to(&mut out, image::ImageFormat::Jpeg).is_ok() {
                return out.into_inner();
            }
        }
    }
    raw_bytes.to_vec()
}

/// Load cover art for a track: embedded tag first, then cover.jpg in the folder.
pub fn load_cover(path: &Path) -> Option<Vec<u8>> {
    let raw = load_cover_full(path)?;
    Some(downscale_cover(&raw, 512))
}

/// Load cover art at its original resolution, for the enlarged cover viewer and mini player.
pub fn load_cover_full(path: &Path) -> Option<Vec<u8>> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let embedded = tagged.primary_tag().and_then(|t| {
        t.pictures().iter().find(|p| {
            matches!(
                p.pic_type(),
                lofty::picture::PictureType::CoverFront | lofty::picture::PictureType::Other
            )
        })
        .map(|p| p.data().to_vec())
    });
    embedded.or_else(|| cover_from_folder(path))
}

// ── Internal ───────────────────────────────────────────────────────────────────

struct TrackInfo {
    title: String,
    artist: String,
    album_artist: Option<String>,
    album: String,
    track_number: Option<u32>,
    disc_number: Option<u32>,
    duration_ms: u64,
    genre: String,
    year: Option<u32>,
    lyrics: String,
    liked: bool,
}

fn read_tags(path: &Path) -> Result<TrackInfo> {
    let tagged = Probe::open(path)?.read()?;
    let duration_ms = tagged.properties().duration().as_millis() as u64;
    let tags = tagged.primary_tag();

    let unknown = crate::locale::get().unknown;

    let title = tags
        .and_then(|t| t.title())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(unknown)
                .to_string()
        });

    let folder_artist = path.parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .or_else(|| {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
        })
        .unwrap_or(unknown)
        .to_string();

    let folder_album = path.parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or(unknown)
        .to_string();

    let artist = tags
        .and_then(|t| t.artist())
        .map(|s| s.to_string())
        .unwrap_or(folder_artist);

    let album_artist = tags
        .and_then(|t| t.get_string(&lofty::tag::ItemKey::AlbumArtist))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let album = tags
        .and_then(|t| t.album())
        .map(|s| s.to_string())
        .unwrap_or(folder_album);

    let track_number = tags.and_then(|t| {
        t.track().or_else(|| {
            t.get_string(&lofty::tag::ItemKey::TrackNumber)
                .and_then(|s| s.split('/').next())
                .and_then(|s| s.trim().parse::<u32>().ok())
        })
    });
    let disc_number = tags.and_then(|t| {
        t.disk().or_else(|| {
            t.get_string(&lofty::tag::ItemKey::DiscNumber)
                .and_then(|s| s.split('/').next())
                .and_then(|s| s.trim().parse::<u32>().ok())
        })
    });
    let year = tags.and_then(|t| t.year());

    let genre = tags
        .and_then(|t| t.genre())
        .map(|s| s.to_string())
        .unwrap_or_else(|| unknown.to_string());

    let mut lyrics = tags
        .and_then(|t| t.get_string(&lofty::tag::ItemKey::Lyrics))
        .map(|s| s.to_string())
        .unwrap_or_default();
    // Fallback: sidecar .lrc file with same stem (e.g. song.lrc next to song.flac)
    if lyrics.trim().is_empty() {
        let lrc_path = path.with_extension("lrc");
        let lrc_path_upper = path.with_extension("LRC");
        let candidate = if lrc_path.exists() {
            Some(lrc_path)
        } else if lrc_path_upper.exists() {
            Some(lrc_path_upper)
        } else {
            None
        };
        if let Some(p) = candidate {
            if let Ok(s) = std::fs::read_to_string(&p) {
                if !s.trim().is_empty() {
                    lyrics = s;
                }
            }
        }
    }

    let liked = tags
        .map(|t| {
            t.get_string(&ItemKey::Unknown("xLIKE".to_string())) == Some("1")
                || t.get_string(&ItemKey::Unknown("XLIKE".to_string())) == Some("1")
                || t.get_string(&ItemKey::Unknown("xlike".to_string())) == Some("1")
                || t.get_string(&ItemKey::Unknown("RATING".to_string())) == Some("100")
                || t.get_string(&ItemKey::Unknown("rating".to_string())) == Some("100")
        })
        .unwrap_or(false);

    Ok(TrackInfo { title, artist, album_artist, album, track_number, disc_number, duration_ms, genre, year, lyrics, liked })
}

fn cover_from_folder(path: &Path) -> Option<Vec<u8>> {
    let dir = path.parent()?;
    for name in COVER_FILENAMES {
        if let Ok(data) = std::fs::read(dir.join(name)) {
            return Some(data);
        }
    }
    None
}

pub fn write_tags(
    path: &Path,
    title: &str,
    artist: &str,
    album_artist: Option<&str>,
    album: &str,
    genre: &str,
    track_number: Option<u32>,
    disc_number: Option<u32>,
    cover_path: Option<&str>,
    year: Option<u32>,
    lyrics: Option<&str>,
) -> Result<()> {
    let mut tagged_file = Probe::open(path)?.read()?;

    if tagged_file.primary_tag_mut().is_none() {
        tagged_file.insert_tag(lofty::tag::Tag::new(tagged_file.primary_tag_type()));
    }
    let tag = tagged_file.primary_tag_mut().unwrap();

    tag.set_title(title.to_string());
    tag.set_artist(artist.to_string());
    if let Some(aa) = album_artist {
        let trimmed = aa.trim();
        if trimmed.is_empty() {
            tag.remove_key(&lofty::tag::ItemKey::AlbumArtist);
        } else {
            tag.insert_text(lofty::tag::ItemKey::AlbumArtist, trimmed.to_string());
        }
    }
    tag.set_album(album.to_string());
    tag.set_genre(genre.to_string());
    if let Some(num) = track_number {
        tag.set_track(num);
    } else {
        tag.remove_track();
    }
    if let Some(num) = disc_number {
        tag.set_disk(num);
    } else {
        tag.remove_disk();
    }
    if let Some(yr) = year {
        tag.set_year(yr);
    } else {
        tag.remove_year();
    }

    if let Some(lyr) = lyrics {
        tag.insert_text(lofty::tag::ItemKey::Lyrics, lyr.to_string());
    }

    if let Some(cp) = cover_path {
        if let Ok(cover_data) = std::fs::read(cp) {
            let mime = if cp.to_lowercase().ends_with(".png") {
                "image/png".to_string()
            } else {
                "image/jpeg".to_string()
            };
            let picture = lofty::picture::Picture::new_unchecked(
                lofty::picture::PictureType::CoverFront,
                Some(lofty::picture::MimeType::Unknown(mime)),
                None,
                cover_data.clone(),
            );
            while !tag.pictures().is_empty() {
                tag.remove_picture(0);
            }
            tag.push_picture(picture);

            // Also write a copy to parent folder as cover.jpg for quick filesystem access
            if let Some(parent) = path.parent() {
                let folder_cover = parent.join("cover.jpg");
                let _ = std::fs::write(folder_cover, cover_data);
            }
        }
    }

    tagged_file.remove(lofty::tag::TagType::Id3v1);
    // Atomic: copy → save on tmp → rename (same dir, same FS) — preserve extension for Probe
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("mp3");
    let tmp = path.with_extension(format!("tmp.{}", ext));
    std::fs::copy(path, &tmp)?;
    tagged_file.save_to_path(&tmp, Default::default())?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a silent WAV with a `dim`x`dim` noise PNG embedded as its front cover.
    fn write_wav_with_cover(path: &Path, dim: u32) {
        let samples: u32 = 4410;
        let data_len = samples * 2;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&44_100u32.to_le_bytes());
        wav.extend_from_slice(&88_200u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.resize(wav.len() + data_len as usize, 0);
        std::fs::write(path, wav).unwrap();

        // Noise keeps the PNG well above downscale_cover's 100 KB pass-through limit.
        let mut seed: u32 = 0x1234_5678;
        let img = image::RgbImage::from_fn(dim, dim, |_, _| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let [r, g, b, _] = seed.to_le_bytes();
            image::Rgb([r, g, b])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();

        let mut tag = Tag::new(lofty::tag::TagType::Id3v2);
        tag.push_picture(lofty::picture::Picture::new_unchecked(
            lofty::picture::PictureType::CoverFront,
            Some(lofty::picture::MimeType::Png),
            None,
            png.into_inner(),
        ));
        tag.save_to_path(path, WriteOptions::default()).unwrap();
    }

    #[test]
    fn load_cover_full_keeps_original_resolution() {
        let dir = std::env::temp_dir().join(format!("omatunes-cover-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("track.wav");
        write_wav_with_cover(&track, 1200);

        let full = image::load_from_memory(&load_cover_full(&track).unwrap()).unwrap();
        let thumb = image::load_from_memory(&load_cover(&track).unwrap()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!((full.width(), full.height()), (1200, 1200));
        assert_eq!((thumb.width(), thumb.height()), (512, 512));
    }

    #[test]
    fn album_artist_round_trips_and_clears() {
        let dir = std::env::temp_dir().join(format!("omatunes-aa-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("track.wav");
        write_wav_with_cover(&track, 32);

        write_tags(
            &track,
            "Get Lucky",
            "Daft Punk feat. Pharrell Williams",
            Some("Daft Punk"),
            "Random Access Memories",
            "Electronic",
            Some(8),
            Some(1),
            None,
            Some(2013),
            None,
        ).unwrap();

        let info = read_tags(&track).unwrap();
        assert_eq!(info.artist, "Daft Punk feat. Pharrell Williams");
        assert_eq!(info.album_artist.as_deref(), Some("Daft Punk"));

        // Passing Some("") removes the AlbumArtist tag cleanly
        write_tags(
            &track,
            "Get Lucky",
            "Daft Punk feat. Pharrell Williams",
            Some(""),
            "Random Access Memories",
            "Electronic",
            Some(8),
            Some(1),
            None,
            Some(2013),
            None,
        ).unwrap();
        let info_cleared = read_tags(&track).unwrap();
        assert_eq!(info_cleared.album_artist, None);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn ogg_crc(data: &[u8]) -> u32 {
        let mut table = [0u32; 256];
        for (i, entry) in table.iter_mut().enumerate() {
            let mut r = (i as u32) << 24;
            for _ in 0..8 {
                r = if r & 0x8000_0000 != 0 {
                    (r << 1) ^ 0x04c1_1db7
                } else {
                    r << 1
                };
            }
            *entry = r;
        }
        let mut crc = 0u32;
        for &b in data {
            crc = (crc << 8) ^ table[(((crc >> 24) as u8) ^ b) as usize];
        }
        crc
    }

    fn ogg_page(header_type: u8, granule: i64, seq: u32, packet: &[u8]) -> Vec<u8> {
        let mut segments = Vec::new();
        let mut remaining = packet.len();
        while remaining >= 255 {
            segments.push(255);
            remaining -= 255;
        }
        segments.push(remaining as u8);

        let mut page = Vec::with_capacity(27 + segments.len() + packet.len());
        page.extend_from_slice(b"OggS");
        page.push(0);
        page.push(header_type);
        page.extend_from_slice(&granule.to_le_bytes());
        page.extend_from_slice(&1u32.to_le_bytes());
        page.extend_from_slice(&seq.to_le_bytes());
        page.extend_from_slice(&0u32.to_le_bytes());
        page.push(segments.len() as u8);
        page.extend_from_slice(&segments);
        page.extend_from_slice(packet);
        let crc = ogg_crc(&page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        page
    }

    /// Builds a minimal Opus/Ogg stream whose `OpusTags` comment is `pad_comment_len`
    /// bytes long (including `PAD=`). Liking it adds `RATING=100` and `xLIKE=1`,
    /// letting the test target a rewritten comment packet whose length is an exact
    /// multiple of 255 bytes.
    fn write_minimal_opus(path: &Path, pad_comment_len: usize) {
        let mut head = b"OpusHead".to_vec();
        head.extend_from_slice(&[1, 2]); // version, channels
        head.extend_from_slice(&0u16.to_le_bytes()); // pre-skip
        head.extend_from_slice(&48_000u32.to_le_bytes()); // input rate
        head.extend_from_slice(&0i16.to_le_bytes()); // output gain
        head.push(0); // channel mapping family

        let mut tags = b"OpusTags".to_vec();
        let vendor = b"test";
        tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
        tags.extend_from_slice(vendor);
        tags.extend_from_slice(&1u32.to_le_bytes());
        let comment = format!("PAD={}", "x".repeat(pad_comment_len - 4));
        tags.extend_from_slice(&(comment.len() as u32).to_le_bytes());
        tags.extend_from_slice(comment.as_bytes());

        let mut file = Vec::new();
        file.extend_from_slice(&ogg_page(0x02, 0, 0, &head));
        file.extend_from_slice(&ogg_page(0x00, -1, 1, &tags));
        file.extend_from_slice(&ogg_page(0x04, 960, 2, &[0xF8, 0xFF, 0xFE]));
        std::fs::write(path, file).unwrap();
    }

    #[test]
    fn opus_like_write_survives_comment_packet_on_255_byte_boundary() {
        let dir = std::env::temp_dir().join(format!(
            "omatunes-opus-tag-boundary-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("track.opus");
        // 445-byte PAD comment + tags overhead + RATING=100 + xLIKE=1 == 510 bytes
        // (an exact multiple of 255, the Ogg lacing edge case that used to corrupt files).
        write_minimal_opus(&track, 445);
        assert!(read_tags(&track).is_ok(), "baseline Opus fixture should be readable");

        write_like_status_atomic(&track, true).unwrap();
        let info = read_tags(&track).expect("liked Opus track must remain readable");
        assert!(info.liked, "liked status should round-trip through file tags");

        write_like_status_atomic(&track, false).unwrap();
        let info = read_tags(&track).expect("unliked Opus track must remain readable");
        assert!(!info.liked, "unlike should clear liked status");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_scan_media_dir() {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        let music_dir = PathBuf::from(home).join("Music");
        let tracks = scan_folder(&music_dir);
        println!("scan_folder returned {} tracks from MediaDrive!", tracks.len());
        if tracks.is_empty() {
            // Check why read_tags fails on sample track
            for entry in WalkDir::new(&music_dir).into_iter().filter_map(|e| e.ok()) {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("opus") {
                    let err = read_tags(p).err();
                    println!("Failed to read_tags for {:?}: {:?}", p, err);
                    break;
                }
            }
        }
        assert!(!tracks.is_empty(), "scan_folder should find tracks!");
    }
}


