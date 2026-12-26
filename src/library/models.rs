use std::path::PathBuf;
use std::time::Duration;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct Track {


    pub id: i64,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album_artist: Option<String>,
    pub album: String,
    pub album_id: i64,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration: Duration,
    pub cover_data: Option<Vec<u8>>,
    pub genre: String,
    pub year: Option<u32>,
    pub play_count: u32,
    pub liked: bool,
    pub date_played: Option<String>,
    pub lyrics: String,
}

impl Track {
    pub fn duration_str(&self) -> String {
        let secs = self.duration.as_secs();
        let m = secs / 60;
        let s = secs % 60;
        format!("{m}:{s:02}")
    }

    pub fn primary_genre(&self) -> &str {
        self.genre.split("; ").next().unwrap_or(&self.genre)
    }

    pub fn genres(&self) -> Vec<&str> {
        if self.genre.contains("; ") {
            self.genre.split("; ").filter(|g| !g.is_empty()).collect()
        } else {
            vec![self.genre.as_str()]
        }
    }

    /// Artist name used when browsing the Artists sidebar: returns `album_artist`
    /// when `use_album_artist` is enabled and non-empty, otherwise falls back to
    /// the track's `artist` (or `"Unknown Artist"` if empty).
    pub fn browse_artist(&self, use_album_artist: bool) -> &str {
        if use_album_artist {
            if let Some(ref aa) = self.album_artist {
                let trimmed = aa.trim();
                if !trimmed.is_empty() {
                    return trimmed;
                }
            }
        }
        if self.artist.trim().is_empty() {
            "Unknown Artist"
        } else {
            &self.artist
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    pub cover_data: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct Artist {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub track_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(artist: &str, album_artist: Option<&str>) -> Track {
        Track {
            id: 1,
            path: PathBuf::from("/music/test.flac"),
            title: "Get Lucky".into(),
            artist: artist.into(),
            album_artist: album_artist.map(|s| s.to_string()),
            album: "Random Access Memories".into(),
            album_id: 1,
            track_number: Some(8),
            disc_number: Some(1),
            duration: Duration::from_secs(248),
            cover_data: None,
            genre: "Electronic".into(),
            year: Some(2013),
            play_count: 0,
            liked: false,
            date_played: None,
            lyrics: String::new(),
        }
    }

    #[test]
    fn browse_artist_respects_toggle_and_fallbacks() {
        let feat = sample_track("Daft Punk feat. Pharrell Williams", Some("Daft Punk"));
        assert_eq!(feat.browse_artist(false), "Daft Punk feat. Pharrell Williams");
        assert_eq!(feat.browse_artist(true), "Daft Punk");

        let no_aa = sample_track("Radiohead", None);
        assert_eq!(no_aa.browse_artist(true), "Radiohead");

        let blank_aa = sample_track("Radiohead", Some("   "));
        assert_eq!(blank_aa.browse_artist(true), "Radiohead");

        let empty_both = sample_track("", None);
        assert_eq!(empty_both.browse_artist(false), "Unknown Artist");
        assert_eq!(empty_both.browse_artist(true), "Unknown Artist");
    }
}
