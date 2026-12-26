use std::collections::{HashMap, HashSet, BTreeMap};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use serde::{Serialize, Deserialize};

static STATS: std::sync::OnceLock<Mutex<StatsDb>> = std::sync::OnceLock::new();
static STATS_DIRTY: AtomicBool = AtomicBool::new(false);
static STATS_FLUSH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct DayStats {
    pub total_minutes: f64,
    pub track_play_count: u32,
    pub artist_minutes: HashMap<String, f64>,
    pub artist_track_counts: HashMap<String, u32>,
    pub track_play_counts: HashMap<PathBuf, u32>,
    #[serde(default)]
    pub genre_minutes: HashMap<String, f64>,
    #[serde(default)]
    pub album_minutes: HashMap<String, f64>,
    #[serde(default)]
    pub longest_session_minutes: f64,
    #[serde(default)]
    pub genre_track_counts: HashMap<String, u32>,
    #[serde(default)]
    pub album_track_counts: HashMap<String, u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct EarnedAchievement {
    pub entity_type: String,     // "Artist", "Album", or "Genre"
    pub entity_name: String,
    pub period: String,          // "Daily", "Weekly", "Monthly", "Yearly", "All-Time"
    pub tier: String,            // "Bronze", "Silver", "Gold", "Platinum", "Legendary"
    pub date_earned: String,     // "YYYY-MM-DD"
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct RankChange {
    pub direction: String, // "up" or "down"
    pub timestamp: i64,    // Unix timestamp in seconds
    #[serde(default)]
    pub date: String,      // "YYYY-MM-DD"
}

pub type YearlyStats = DayStats;

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct YearlyExtras {
    /// Listening minutes broken down by local hour of day (0..=23)
    pub hourly_minutes: Vec<f64>,
    /// Per-month (1..=12) artist listening minutes for Musical Seasons
    pub monthly_artist_minutes: HashMap<u32, HashMap<String, f64>>,
    /// Per-month (1..=12) genre listening minutes for Musical Seasons
    pub monthly_genre_minutes: HashMap<u32, HashMap<String, f64>>,
    /// First track played during the year: (path, "YYYY-MM-DD")
    pub first_track: Option<(PathBuf, String)>,
    /// Most recent / final track played during the year: (path, "YYYY-MM-DD")
    pub last_track: Option<(PathBuf, String)>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct StatsDb {
    pub daily_buckets: HashMap<String, DayStats>, // Key: "YYYY-MM-DD"
    // Legacy counters from waybar_omatunes_session.pkl before day-bucket tracking
    #[serde(default)]
    pub legacy_tracks: u32,
    #[serde(default)]
    pub legacy_minutes: f64,
    #[serde(default)]
    pub legacy_artist_minutes: HashMap<String, f64>,
    #[serde(default)]
    pub legacy_artist_tracks: HashMap<String, u32>,
    #[serde(default)]
    pub last_active_timestamp: Option<i64>,
    #[serde(default)]
    pub current_session_accum_secs: f64,

    // Running all-time artist/genre play counts (updated on every track play)
    #[serde(default)]
    pub all_time_artist_tracks: HashMap<String, u32>,
    #[serde(default)]
    pub all_time_genre_tracks: HashMap<String, u32>,

    // Awarded milestones to avoid re-awarding
    #[serde(default)]
    pub artist_milestones_awarded: HashMap<String, HashSet<String>>,
    #[serde(default)]
    pub genre_milestones_awarded: HashMap<String, HashSet<String>>,
    #[serde(default)]
    pub daily_milestones_awarded: HashMap<String, HashSet<u32>>,

    // Top-10 snapshot for ladder change detection
    #[serde(default)]
    pub previous_top_10_snapshot: Vec<(String, f64)>,

    // One-time backfill: legacy album data split evenly across albums
    #[serde(default)]
    pub legacy_albums_populated_v2: bool,
    #[serde(default)]
    pub legacy_album_minutes: HashMap<String, f64>,
    #[serde(default)]
    pub legacy_album_tracks: HashMap<String, u32>,

    // One-time backfill: infer historical track-level play counts
    #[serde(default)]
    pub legacy_track_counts_populated: bool,

    // New Achievement System and Yearly buckets
    #[serde(default)]
    pub yearly_buckets: HashMap<u32, YearlyStats>,
    #[serde(default)]
    pub earned_achievements: Vec<EarnedAchievement>,
    #[serde(default)]
    pub legacy_genre_minutes: HashMap<String, f64>,
    #[serde(default)]
    pub artist_rank_changes: HashMap<String, RankChange>,
    #[serde(default)]
    pub album_rank_changes: HashMap<String, RankChange>,
    #[serde(default)]
    pub genre_rank_changes: HashMap<String, RankChange>,
    #[serde(default)]
    pub previous_artist_ranks: HashMap<String, usize>,
    #[serde(default)]
    pub previous_album_ranks: HashMap<String, usize>,
    #[serde(default)]
    pub previous_genre_ranks: HashMap<String, usize>,
    #[serde(default)]
    pub viewed_rank_changes: HashSet<String>,
    // Future-proof yearly extras (24h clock, monthly seasons, bookends) & frozen Wrapped snapshots
    #[serde(default)]
    pub yearly_extras: HashMap<u32, YearlyExtras>,
    #[serde(default)]
    pub wrapped_snapshots: HashMap<u32, crate::wrapped::WrappedSnapshot>,
}

impl StatsDb {
    pub fn load() -> Self {
        let path = crate::paths::stats();
        if !path.exists() {
            return StatsDb::default();
        }
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = crate::paths::stats();
        Self::save_to_path(&path, self);
    }

    pub fn save_to_path(path: &std::path::Path, stats: &StatsDb) {
        let start = std::time::Instant::now();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        if let Ok(json) = serde_json::to_string(stats) {
            let tmp_path = path.with_extension("tmp");
            if std::fs::write(&tmp_path, json).is_ok() {
                let _ = std::fs::rename(&tmp_path, path);
            }
        }
        let duration = start.elapsed();
        eprintln!("[stats::flush] Background save completed in {:?}", duration);
    }
}

pub fn init() {
    let db = StatsDb::load();
    STATS.get_or_init(|| Mutex::new(db));
    prune_old_buckets();
}

pub fn prune_old_buckets() {
    write(|db| {
        let cutoff = chrono::Local::now().naive_local().date() - chrono::Duration::days(35);
        prune_old_buckets_internal(db, cutoff);
    });
    flush();
}

pub fn prune_old_buckets_internal(db: &mut StatsDb, cutoff: chrono::NaiveDate) {
    let mut days_to_prune = Vec::new();

    for (date_str, day) in &db.daily_buckets {
        if let Some(date) = parse_date(date_str) {
            if date < cutoff {
                if !day.artist_minutes.is_empty() || !day.track_play_counts.is_empty() {
                    days_to_prune.push(date_str.clone());
                }
            }
        }
    }

    if days_to_prune.is_empty() {
        return;
    }

    for date_str in days_to_prune {
        if let Some(mut day) = db.daily_buckets.remove(&date_str) {
            for (artist, mins) in &day.artist_minutes {
                *db.legacy_artist_minutes.entry(artist.clone()).or_default() += mins;
            }
            for (artist, count) in &day.artist_track_counts {
                *db.legacy_artist_tracks.entry(artist.clone()).or_default() += count;
            }
            for (album, mins) in &day.album_minutes {
                *db.legacy_album_minutes.entry(album.clone()).or_default() += mins;
            }
            for (album, count) in &day.album_track_counts {
                *db.legacy_album_tracks.entry(album.clone()).or_default() += count;
            }
            for (genre, mins) in &day.genre_minutes {
                *db.legacy_genre_minutes.entry(genre.clone()).or_default() += mins;
            }

            // Clear maps to reclaim disk/memory footprint
            day.artist_minutes.clear();
            day.artist_track_counts.clear();
            day.track_play_counts.clear();
            day.genre_minutes.clear();
            day.album_minutes.clear();
            day.genre_track_counts.clear();
            day.album_track_counts.clear();

            // Re-insert bucket container with only overall day-minutes/plays to preserve streak logic
            db.daily_buckets.insert(date_str, day);
        }
    }
}

pub fn get<F, R>(f: F) -> R
where
    F: FnOnce(&StatsDb) -> R,
{
    let guard = STATS.get_or_init(|| Mutex::new(StatsDb::load())).lock().unwrap();
    f(&guard)
}

pub fn write<F, R>(f: F) -> R
where
    F: FnOnce(&mut StatsDb) -> R,
{
    let mut guard = STATS.get_or_init(|| Mutex::new(StatsDb::load())).lock().unwrap();
    let res = f(&mut guard);
    STATS_DIRTY.store(true, Ordering::Release);
    res
}

pub fn flush() {
    if !STATS_DIRTY.load(Ordering::Acquire) {
        return;
    }
    if STATS_FLUSH_IN_PROGRESS
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let json_data = {
        if let Ok(guard) = STATS.get_or_init(|| Mutex::new(StatsDb::load())).lock() {
            STATS_DIRTY.store(false, Ordering::Release);
            serde_json::to_string(&*guard).ok()
        } else {
            None
        }
    };
    if let Some(json) = json_data {
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            let path = crate::paths::stats();
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).ok();
            }
            let tmp_path = path.with_extension("tmp");
            if std::fs::write(&tmp_path, &json).is_ok() {
                let _ = std::fs::rename(&tmp_path, &path);
            }
            let duration = start.elapsed();
            eprintln!("[stats::flush] Background save completed in {:?}", duration);
            STATS_FLUSH_IN_PROGRESS.store(false, Ordering::Release);
            if STATS_DIRTY.load(Ordering::Acquire) {
                flush();
            }
        });
    } else {
        STATS_FLUSH_IN_PROGRESS.store(false, Ordering::Release);
    }
}

pub fn flush_sync() {
    if STATS_DIRTY.swap(false, Ordering::AcqRel) {
        if let Ok(guard) = STATS.get_or_init(|| Mutex::new(StatsDb::load())).lock() {
            guard.save();
        }
    }
    STATS_FLUSH_IN_PROGRESS.store(false, Ordering::Release);
}

pub const ARTIST_THRESHOLDS: [u32; 5] = [50, 150, 300, 500, 1000];
pub const ALBUM_THRESHOLDS: [u32; 5] = [50, 150, 300, 500, 1000];
pub const GENRE_THRESHOLDS: [u32; 5] = [100, 300, 600, 1000, 2000];

pub const TIERS: [&str; 5] = ["Bronze Trophy", "Silver Trophy", "Gold Trophy", "Platinum Crown", "Legendary Gem"];

pub fn get_achievement_score(period: &str, tier: &str) -> u32 {
    match tier {
        "Bronze Trophy" => 1,
        "Silver Trophy" => 2,
        "Gold Trophy" => 3,
        "Platinum Crown" => 4,
        "Legendary Gem" => 5,
        "Bronze" | "Bronze Ribbon" | "Bronze Medal" => 1,
        "Silver" | "Silver Ribbon" | "Silver Medal" => 2,
        "Gold" | "Gold Ribbon" | "Gold Medal" => 3,
        "Platinum" | "Platinum Crown" => 4,
        "Legendary" | "Legendary Gem" => 5,
        _ => 0,
    }
}

pub fn get_highest_achievement(entity_type: &str, entity_name: &str) -> Option<EarnedAchievement> {
    get(|db| {
        db.earned_achievements.iter()
            .filter(|a| a.entity_type == entity_type && a.entity_name == entity_name)
            .max_by_key(|a| get_achievement_score(&a.period, &a.tier))
            .cloned()
    })
}

pub fn get_artist_play_count(artist: &str, tracks: &[crate::library::models::Track]) -> u32 {
    tracks.iter()
        .filter(|t| t.artist == artist)
        .map(|t| t.play_count)
        .sum()
}

pub fn get_album_play_count(album: &str, tracks: &[crate::library::models::Track]) -> u32 {
    tracks.iter()
        .filter(|t| t.album == album)
        .map(|t| t.play_count)
        .sum()
}

pub fn get_genre_play_count(genre: &str, tracks: &[crate::library::models::Track]) -> u32 {
    tracks.iter()
        .filter(|t| {
            if t.genre.contains("; ") {
                t.genre.split("; ").any(|g| g.trim() == genre)
            } else {
                t.genre.trim() == genre
            }
        })
        .map(|t| t.play_count)
        .sum()
}

pub fn get_earned_tiers(entity_type: &str, play_count: u32) -> Vec<&'static str> {
    let thresholds = match entity_type {
        "Artist" => &ARTIST_THRESHOLDS,
        "Album" => &ALBUM_THRESHOLDS,
        "Genre" => &GENRE_THRESHOLDS,
        _ => return Vec::new(),
    };
    let mut earned = Vec::new();
    if play_count >= thresholds[0] { earned.push("Bronze Trophy"); }
    if play_count >= thresholds[1] { earned.push("Silver Trophy"); }
    if play_count >= thresholds[2] { earned.push("Gold Trophy"); }
    if play_count >= thresholds[3] { earned.push("Platinum Crown"); }
    if play_count >= thresholds[4] { earned.push("Legendary Gem"); }
    earned
}

pub fn check_and_award_new_system(
    db: &mut StatsDb,
    entity_type: &str,
    entity_name: &str,
    play_count: u32,
    date_str: &str,
    new_awards: &mut Vec<EarnedAchievement>,
) {
    let earned = get_earned_tiers(entity_type, play_count);
    for tier in earned {
        let already = db.earned_achievements.iter().any(|a| {
            a.entity_type == entity_type
                && a.entity_name == entity_name
                && a.tier == tier
        });
        if !already {
            let award = EarnedAchievement {
                entity_type: entity_type.to_string(),
                entity_name: entity_name.to_string(),
                period: "All-Time".to_string(),
                tier: tier.to_string(),
                date_earned: date_str.to_string(),
            };
            db.earned_achievements.push(award.clone());
            new_awards.push(award);
        }
    }
}

pub fn check_ladder_changes(db: &mut StatsDb) -> Vec<(String, String, Option<String>, String, usize)> {
    let mut toasts = Vec::new();

    let mut all_artist_minutes: HashMap<String, f64> = db.legacy_artist_minutes.clone();
    for (_, day) in &db.daily_buckets {
        for (a, m) in &day.artist_minutes {
            *all_artist_minutes.entry(a.clone()).or_default() += m;
        }
    }
    let mut ranked: Vec<(String, f64)> = all_artist_minutes.into_iter().collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked.truncate(10);

    if db.previous_top_10_snapshot.is_empty() {
        db.previous_top_10_snapshot = ranked;
        return toasts;
    }

    if db.previous_top_10_snapshot != ranked {
        let prev_artists: Vec<&str> = db.previous_top_10_snapshot.iter().map(|(a, _)| a.as_str()).collect();
        let cur_artists: Vec<&str> = ranked.iter().map(|(a, _)| a.as_str()).collect();

        for (i, artist_name) in cur_artists.iter().enumerate() {
            if i >= prev_artists.len() {
                break;
            }
            if *artist_name != prev_artists[i] {
                let new_pos = i + 1;
                let displaced = prev_artists[i];

                let old_pos = prev_artists.iter().position(|&a| a == *artist_name)
                    .map(|p| p + 1);

                let displaced_new_pos = cur_artists.iter().position(|&a| a == displaced)
                    .map(|p| p + 1);

                let mut msg_parts = Vec::new();

                match old_pos {
                    Some(_from) => {
                        let ladder_title = "LADDER CHANGE".to_string();
                        msg_parts.push(format!(
                            "**{}** has knocked **{}** out of the #{} spot",
                            artist_name, displaced, new_pos
                        ));
                        msg_parts.push(format!(
                            "  \u{f062} **{}** \u{2192} #{}",
                            artist_name, new_pos
                        ));
                        match displaced_new_pos {
                            Some(dp) => {
                                msg_parts.push(format!("  \u{f063} **{}** \u{2192} #{}", displaced, dp));
                            }
                            None => {
                                msg_parts.push(format!("  \u{f063} **{}** out of Top 10", displaced));
                            }
                        }
                        toasts.push((ladder_title, msg_parts.join("\n"), Some(artist_name.to_string()), displaced.to_string(), new_pos));
                    }
                    None => {
                        let entry_title = "ENTERED TOP 10!".to_string();
                        msg_parts.push(format!(
                            "**{}** has entered the Top 10 at #{}!",
                            artist_name, new_pos
                        ));
                        msg_parts.push(format!(
                            "  \u{f062} **{}** \u{2192} #{}",
                            artist_name, new_pos
                        ));
                        match displaced_new_pos {
                            Some(dp) => {
                                msg_parts.push(format!(
                                    "  \u{f063} **{}** \u{2192} #{}",
                                    displaced, dp
                                ));
                            }
                            None => {
                                msg_parts.push(format!(
                                    "  \u{f063} **{}** out of Top 10",
                                    displaced
                                ));
                            }
                        }
                        toasts.push((entry_title, msg_parts.join("\n"), Some(artist_name.to_string()), displaced.to_string(), new_pos));
                    }
                }
                break; // Only one ladder toast per change
            }
        }
        db.previous_top_10_snapshot = ranked;
    }

    toasts
}

pub fn add_playback_time(artist: &str, album: &str, genre: &str, secs: f64) -> (Vec<EarnedAchievement>, Vec<(String, String, Option<String>, String, usize)>) {
    let now_dt = chrono::Local::now();
    let date_str = now_dt.format("%Y-%m-%d").to_string();
    use chrono::Datelike;
    let current_year = now_dt.date_naive().year() as u32;
    let now_ts = now_dt.timestamp();
    let minutes = secs / 60.0;

    let mut new_awards = Vec::new();
    let mut ladder_toasts = Vec::new();

    write(|db| {
        // Handle Session Closing Check (30 minutes = 1800 seconds)
        if let Some(last_ts) = db.last_active_timestamp {
            if now_ts - last_ts > 1800 {
                db.current_session_accum_secs = 0.0;
            }
        } else {
            db.current_session_accum_secs = 0.0;
        }

        db.current_session_accum_secs += secs;
        db.last_active_timestamp = Some(now_ts);

        // 1. Daily bucket accumulation
        let day = db.daily_buckets.entry(date_str.clone()).or_default();
        day.total_minutes += minutes;

        let artist_entry = day.artist_minutes.entry(artist.to_string()).or_default();
        *artist_entry += minutes;

        let clean_album = if album.trim().is_empty() { "Unknown".to_string() } else { album.trim().to_string() };
        let album_entry = day.album_minutes.entry(clean_album.clone()).or_default();
        *album_entry += minutes;

        if genre.contains("; ") {
            for g in genre.split("; ") {
                let clean = if g.trim().is_empty() { "Unknown" } else { g.trim() };
                let genre_entry = day.genre_minutes.entry(clean.to_string()).or_default();
                *genre_entry += minutes;
            }
        } else {
            let clean_genre = if genre.trim().is_empty() { "Unknown" } else { genre.trim() };
            let genre_entry = day.genre_minutes.entry(clean_genre.to_string()).or_default();
            *genre_entry += minutes;
        }

        let session_mins = db.current_session_accum_secs / 60.0;
        if session_mins > day.longest_session_minutes {
            day.longest_session_minutes = session_mins;
        }

        // 2. Yearly bucket accumulation
        let yr_stats = db.yearly_buckets.entry(current_year).or_default();
        yr_stats.total_minutes += minutes;
        if session_mins > yr_stats.longest_session_minutes {
            yr_stats.longest_session_minutes = session_mins;
        }

        let yr_artist_entry = yr_stats.artist_minutes.entry(artist.to_string()).or_default();
        *yr_artist_entry += minutes;

        let yr_album_entry = yr_stats.album_minutes.entry(clean_album.clone()).or_default();
        *yr_album_entry += minutes;

        if genre.contains("; ") {
            for g in genre.split("; ") {
                let clean = if g.trim().is_empty() { "Unknown" } else { g.trim() };
                let yr_genre_entry = yr_stats.genre_minutes.entry(clean.to_string()).or_default();
                *yr_genre_entry += minutes;
            }
        } else {
            let clean_genre = if genre.trim().is_empty() { "Unknown" } else { genre.trim() };
            let yr_genre_entry = yr_stats.genre_minutes.entry(clean_genre.to_string()).or_default();
            *yr_genre_entry += minutes;
        }

        // 2b. Yearly extras (24h listening clock + monthly season rollup)
        {
            use chrono::Timelike;
            let hour_idx = (now_dt.hour() as usize).min(23);
            let month_num = now_dt.date_naive().month();
            let extras = db.yearly_extras.entry(current_year).or_default();
            if extras.hourly_minutes.len() != 24 {
                extras.hourly_minutes.resize(24, 0.0);
            }
            extras.hourly_minutes[hour_idx] += minutes;
            *extras
                .monthly_artist_minutes
                .entry(month_num)
                .or_default()
                .entry(artist.to_string())
                .or_default() += minutes;
            if genre.contains("; ") {
                for g in genre.split("; ") {
                    let clean = if g.trim().is_empty() { "Unknown" } else { g.trim() };
                    *extras
                        .monthly_genre_minutes
                        .entry(month_num)
                        .or_default()
                        .entry(clean.to_string())
                        .or_default() += minutes;
                }
            } else {
                let clean_genre = if genre.trim().is_empty() { "Unknown" } else { genre.trim() };
                *extras
                    .monthly_genre_minutes
                    .entry(month_num)
                    .or_default()
                    .entry(clean_genre.to_string())
                    .or_default() += minutes;
            }
        }

        detect_all_time_rank_changes(db);
        ladder_toasts = check_ladder_changes(db);
    });

    (new_awards, ladder_toasts)
}

// ── One-Time Album Data Backfill ────────────────────────────────────────────

pub fn backfill_album_data(tracks: &[crate::library::models::Track]) {
    let mut artist_albums: HashMap<String, Vec<String>> = HashMap::new();
    for track in tracks {
        if !track.artist.is_empty() && !track.album.is_empty() {
            let clean = if track.album.trim().is_empty() { "Unknown".to_string() } else { track.album.trim().to_string() };
            let albums = artist_albums.entry(track.artist.clone()).or_default();
            if !albums.contains(&clean) {
                albums.push(clean);
            }
        }
    }

    write(|db| {
        if db.legacy_albums_populated_v2 {
            return;
        }

        // Backfill legacy artist minutes → split evenly across albums
        for (artist, mins) in &db.legacy_artist_minutes.clone() {
            if let Some(albums) = artist_albums.get(artist) {
                if !albums.is_empty() {
                    let per_album = mins / albums.len() as f64;
                    for album in albums {
                        *db.legacy_album_minutes.entry(album.clone()).or_default() += per_album;
                    }
                }
            }
        }

        // Backfill legacy artist tracks → split evenly across albums
        for (artist, count) in &db.legacy_artist_tracks.clone() {
            if let Some(albums) = artist_albums.get(artist) {
                if !albums.is_empty() {
                    let per_album = *count as f64 / albums.len() as f64;
                    for album in albums {
                        *db.legacy_album_tracks.entry(album.clone()).or_default() += per_album.round() as u32;
                    }
                }
            }
        }

        // Backfill day buckets: handle album_minutes and album_track_counts separately
        for (_, day) in &mut db.daily_buckets {
            if day.album_minutes.is_empty() {
                for (artist, mins) in &day.artist_minutes.clone() {
                    if let Some(albums) = artist_albums.get(artist) {
                        if !albums.is_empty() {
                            let per_album = mins / albums.len() as f64;
                            for album in albums {
                                *day.album_minutes.entry(album.clone()).or_default() += per_album;
                            }
                        }
                    }
                }
            }
            if day.album_track_counts.is_empty() {
                for (artist, count) in &day.artist_track_counts.clone() {
                    if let Some(albums) = artist_albums.get(artist) {
                        if !albums.is_empty() {
                            let per_album = *count as f64 / albums.len() as f64;
                            for album in albums {
                                *day.album_track_counts.entry(album.clone()).or_default() += per_album.round() as u32;
                            }
                        }
                    }
                }
            }
        }

        db.legacy_albums_populated_v2 = true;

        // One-time backfill: infer historical track_play_counts from artist_track_counts
        if !db.legacy_track_counts_populated {
            // Build artist→tracks mapping from library
            let mut artist_tracks_map: HashMap<String, Vec<std::path::PathBuf>> = HashMap::new();
            for track in tracks {
                if !track.artist.is_empty() {
                    artist_tracks_map
                        .entry(track.artist.clone())
                        .or_default()
                        .push(track.path.clone());
                }
            }

            // Backfill day buckets
            for (_, day) in &mut db.daily_buckets {
                if day.track_play_counts.is_empty() && !day.artist_track_counts.is_empty() {
                    for (artist, count) in &day.artist_track_counts.clone() {
                        if *count > 0 {
                            if let Some(track_paths) = artist_tracks_map.get(artist) {
                                if !track_paths.is_empty() {
                                    let per_track = *count / track_paths.len() as u32;
                                    let remainder = *count % track_paths.len() as u32;
                                    for (j, path) in track_paths.iter().enumerate() {
                                        let this_track = if (j as u32) < remainder { per_track + 1 } else { per_track };
                                        if this_track > 0 {
                                            *day.track_play_counts.entry(path.clone()).or_default() += this_track;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            db.legacy_track_counts_populated = true;
        }
    });
    flush();
}

pub fn backfill_achievements(tracks: &[crate::library::models::Track]) {
    write(|db| {
        // Preserve existing earn dates so historical real timestamps aren't wiped on rescan
        let existing_dates: HashMap<(String, String, String), String> = db
            .earned_achievements
            .iter()
            .map(|a| {
                (
                    (a.entity_type.clone(), a.entity_name.clone(), a.tier.clone()),
                    a.date_earned.clone(),
                )
            })
            .collect();
        db.earned_achievements.clear();

        // 1. Gather all unique artists, albums, genres
        let mut artist_plays: HashMap<String, u32> = HashMap::new();
        let mut album_plays: HashMap<String, u32> = HashMap::new();
        let mut genre_plays: HashMap<String, u32> = HashMap::new();

        for track in tracks {
            if track.play_count == 0 {
                continue;
            }
            if !track.artist.trim().is_empty() {
                *artist_plays.entry(track.artist.clone()).or_default() += track.play_count;
            }
            if !track.album.trim().is_empty() {
                *album_plays.entry(track.album.clone()).or_default() += track.play_count;
            }
            if !track.genre.trim().is_empty() {
                let genres: Vec<String> = if track.genre.contains("; ") {
                    track.genre.split("; ").map(|g| g.trim().to_string()).collect()
                } else {
                    vec![track.genre.trim().to_string()]
                };
                for g in genres {
                    if !g.is_empty() {
                        *genre_plays.entry(g).or_default() += track.play_count;
                    }
                }
            }
        }

        let mut dummy = Vec::new();
        for (artist, plays) in artist_plays {
            check_and_award_new_system(db, "Artist", &artist, plays, "Historical", &mut dummy);
        }
        for (album, plays) in album_plays {
            check_and_award_new_system(db, "Album", &album, plays, "Historical", &mut dummy);
        }
        for (genre, plays) in genre_plays {
            check_and_award_new_system(db, "Genre", &genre, plays, "Historical", &mut dummy);
        }
        for award in &mut db.earned_achievements {
            let key = (
                award.entity_type.clone(),
                award.entity_name.clone(),
                award.tier.clone(),
            );
            if let Some(prev_date) = existing_dates.get(&key) {
                award.date_earned = prev_date.clone();
            }
        }
    });
    flush();
}

pub fn on_track_play(
    artist: &str,
    genre: &str,
    album: &str,
    track_path: PathBuf,
    all_tracks: &[crate::library::models::Track],
) -> Vec<(String, String, Option<String>, String, usize)> {
    let mut toasts: Vec<(String, String, Option<String>, String, usize)> = Vec::new();
    let now_dt = chrono::Local::now();
    let date_str = now_dt.format("%Y-%m-%d").to_string();
    use chrono::Datelike;
    let current_year = now_dt.date_naive().year() as u32;

    write(|db| {
        // 1. Accumulate daily / yearly stats for leaderboards (minutes / count)
        let day = db.daily_buckets.entry(date_str.clone()).or_default();
        day.track_play_count += 1;
        *day.artist_track_counts.entry(artist.to_string()).or_default() += 1;
        *day.track_play_counts.entry(track_path.clone()).or_default() += 1;

        let yr_stats = db.yearly_buckets.entry(current_year).or_default();
        yr_stats.track_play_count += 1;
        *yr_stats.artist_track_counts.entry(artist.to_string()).or_default() += 1;
        *yr_stats.album_track_counts.entry(album.to_string()).or_default() += 1;
        *yr_stats.track_play_counts.entry(track_path.clone()).or_default() += 1;

        let extras = db.yearly_extras.entry(current_year).or_default();
        if extras.first_track.is_none() {
            extras.first_track = Some((track_path.clone(), date_str.clone()));
        }
        extras.last_track = Some((track_path.clone(), date_str.clone()));

        let _artist_total = {
            let c = db.all_time_artist_tracks.entry(artist.to_string()).or_default();
            *c += 1;
            *c
        };

        let genre_names: Vec<String> = if genre.contains("; ") {
            genre.split("; ").map(|g| {
                let clean = g.trim();
                if clean.is_empty() { "Unknown".to_string() } else { clean.to_string() }
            }).collect()
        } else {
            let clean = genre.trim();
            vec![if clean.is_empty() { "Unknown".to_string() } else { clean.to_string() }]
        };
        for gn in &genre_names {
            let c = db.all_time_genre_tracks.entry(gn.clone()).or_default();
            *c += 1;
            *day.genre_track_counts.entry(gn.clone()).or_default() += 1;
            *yr_stats.genre_track_counts.entry(gn.clone()).or_default() += 1;
        }
        let clean_album = album.trim();
        if !clean_album.is_empty() {
            *day.album_track_counts.entry(clean_album.to_string()).or_default() += 1;
        }

        // 2. Check and award new system achievements
        let artist_plays = get_artist_play_count(artist, all_tracks);
        let album_plays = get_album_play_count(album, all_tracks);
        
        let mut new_awards = Vec::new();
        check_and_award_new_system(db, "Artist", artist, artist_plays, &date_str, &mut new_awards);
        if !clean_album.is_empty() {
            check_and_award_new_system(db, "Album", clean_album, album_plays, &date_str, &mut new_awards);
        }
        for gn in &genre_names {
            if gn != "Unknown" {
                let genre_plays = get_genre_play_count(gn, all_tracks);
                check_and_award_new_system(db, "Genre", gn, genre_plays, &date_str, &mut new_awards);
            }
        }

        for award in new_awards {
            toasts.push((
                "ACHIEVEMENT UNLOCKED!".to_string(),
                format!("You've earned the {} for **{}**!", award.tier, award.entity_name),
                None,
                String::new(),
                0,
            ));
        }

        // 3. Top-10 ladder change check
        toasts.extend(check_ladder_changes(db));

        detect_all_time_rank_changes(db);
    });

    toasts
}

pub fn ladder_title_for_tier(positions: u32) -> String {
    match positions {
        1 => "LADDER CHANGE".to_string(),
        2 => "MOVING UP!".to_string(),
        3 => "CLIMBING FAST!".to_string(),
        4 => "ON A RAMPAGE!".to_string(),
        _ => "TAKING OVER!".to_string(),
    }
}

pub fn generate_ladder_message(artist: &str, positions: u32, new_pos: usize, overtaken: &[String]) -> String {
    let movement = match positions {
        1 => format!("**{}** has climbed to #{}", artist, new_pos),
        2 => format!("**{}** is on the move! Up 2 to #{}", artist, new_pos),
        3 => format!("**{}** is climbing fast! Up 3 to #{}", artist, new_pos),
        4 => format!("**{}** is on a rampage! Up 4 to #{}", artist, new_pos),
        _ => format!("**{}** is TAKING OVER! Up {} to #{}", artist, positions, new_pos),
    };

    if overtaken.is_empty() {
        return movement;
    }

    let bold_overtaken: Vec<String> = overtaken.iter().map(|s| format!("**{}**", s)).collect();
    let overtaken_list = match bold_overtaken.len() {
        1 => format!("overtaking {}", bold_overtaken[0]),
        2 => format!("overtaking {} and {}", bold_overtaken[0], bold_overtaken[1]),
        _ => {
            let (last, rest) = bold_overtaken.split_last().unwrap();
            let prefix: Vec<&str> = rest.iter().map(|s| s.as_str()).collect();
            format!("overtaking {}, and {}", prefix.join(", "), last)
        }
    };

    format!("{}\n{}", movement, overtaken_list)
}

// ── Aggregation & Query Functions ─────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct PeriodStats {
    pub today_minutes: f64,
    pub yesterday_minutes: f64,
    pub this_week_minutes: f64,
    pub last_week_minutes: f64,
    pub this_month_minutes: f64,
    pub last_month_minutes: f64,
    pub this_year_minutes: f64,
    pub last_year_minutes: f64,
    pub all_time_minutes: f64,
}

#[derive(Debug, Clone, Default)]
pub struct StreakStats {
    pub current_streak: u32,
    pub longest_streak: u32,
}

#[derive(Debug, Clone, Default)]
pub struct UniqueStats {
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub unique_albums: usize,
}

fn parse_date(s: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

pub fn get_period_stats() -> PeriodStats {
    get(|db| {
        let now = chrono::Local::now().naive_local().date();
        let today_str = now.format("%Y-%m-%d").to_string();
        
        let yesterday = now - chrono::Duration::days(1);
        let yesterday_str = yesterday.format("%Y-%m-%d").to_string();
        
        // Weeks start on Monday
        let days_from_monday = now.weekday().num_days_from_monday();
        let monday = now - chrono::Duration::days(days_from_monday as i64);
        let prev_sunday = monday - chrono::Duration::days(1);
        let prev_monday = prev_sunday - chrono::Duration::days(6);
        
        let this_month_prefix = now.format("%Y-%m").to_string();
        let prev_month = if now.month() == 1 {
            format!("{}-12", now.year() - 1)
        } else {
            format!("{}-{:02}", now.year(), now.month() - 1)
        };
        
        let this_year_prefix = now.format("%Y").to_string();
        let prev_year_prefix = (now.year() - 1).to_string();
        
        let mut stats = PeriodStats::default();
        let current_year = now.year() as u32;

        if !db.yearly_buckets.is_empty() {
            stats.all_time_minutes = db.legacy_minutes + db.yearly_buckets.values().map(|y| y.total_minutes).sum::<f64>();
            if let Some(yr_stats) = db.yearly_buckets.get(&current_year) {
                stats.this_year_minutes = yr_stats.total_minutes;
            }
        } else {
            stats.all_time_minutes = db.legacy_minutes;
        }

        for (date_str, day) in &db.daily_buckets {
            if db.yearly_buckets.is_empty() {
                stats.all_time_minutes += day.total_minutes;
                if date_str.starts_with(&this_year_prefix) {
                    stats.this_year_minutes += day.total_minutes;
                }
            }
            
            if date_str == &today_str {
                stats.today_minutes += day.total_minutes;
            }
            if date_str == &yesterday_str {
                stats.yesterday_minutes += day.total_minutes;
            }
            
            if let Some(d) = parse_date(date_str) {
                if d >= monday && d <= now {
                    stats.this_week_minutes += day.total_minutes;
                }
                if d >= prev_monday && d <= prev_sunday {
                    stats.last_week_minutes += day.total_minutes;
                }
            }
            
            if date_str.starts_with(&this_month_prefix) {
                stats.this_month_minutes += day.total_minutes;
            }
            if date_str.starts_with(&prev_month) {
                stats.last_month_minutes += day.total_minutes;
            }
            
            if date_str.starts_with(&prev_year_prefix) {
                stats.last_year_minutes += day.total_minutes;
            }
        }
        
        stats
    })
}

use chrono::Datelike;

pub fn get_streak_stats() -> StreakStats {
    get(|db| {
        let mut active_dates: Vec<chrono::NaiveDate> = db.daily_buckets.iter()
            .filter(|(_, day)| day.total_minutes > 0.0)
            .filter_map(|(date_str, _)| parse_date(date_str))
            .collect();
            
        if active_dates.is_empty() {
            return StreakStats::default();
        }
        
        active_dates.sort();
        active_dates.dedup();
        
        let now = chrono::Local::now().naive_local().date();
        let yesterday = now - chrono::Duration::days(1);
        
        // Compute current streak
        let mut current_streak = 0;
        let mut has_today_or_yesterday = active_dates.contains(&now) || active_dates.contains(&yesterday);
        
        if has_today_or_yesterday {
            let mut check_date = if active_dates.contains(&now) { now } else { yesterday };
            while active_dates.contains(&check_date) {
                current_streak += 1;
                check_date -= chrono::Duration::days(1);
            }
        }
        
        // Compute longest streak
        let mut longest_streak = 0;
        let mut current_run = 0;
        let mut prev_date: Option<chrono::NaiveDate> = None;
        
        for date in active_dates {
            match prev_date {
                Some(prev) => {
                    if date == prev + chrono::Duration::days(1) {
                        current_run += 1;
                    } else if date != prev {
                        current_run = 1;
                    }
                }
                None => {
                    current_run = 1;
                }
            }
            if current_run > longest_streak {
                longest_streak = current_run;
            }
            prev_date = Some(date);
        }
        
        StreakStats {
            current_streak,
            longest_streak,
        }
    })
}

pub fn get_unique_stats(all_tracks: &[crate::library::models::Track]) -> UniqueStats {
    get(|db| {
        let mut tracks_played = std::collections::HashSet::new();
        for yr in db.yearly_buckets.values() {
            for path in yr.track_play_counts.keys() {
                tracks_played.insert(path.clone());
            }
        }
        for (_, day) in &db.daily_buckets {
            for path in day.track_play_counts.keys() {
                tracks_played.insert(path.clone());
            }
        }
        
        let unique_tracks_count = tracks_played.len() + db.legacy_tracks as usize;
        
        // Deduplicate artists and albums from played track paths
        let mut artists = std::collections::HashSet::new();
        let mut albums = std::collections::HashSet::new();
        
        // Load legacy ones
        for artist in db.legacy_artist_minutes.keys() {
            artists.insert(artist.clone());
        }
        
        for path in &tracks_played {
            if let Some(track) = all_tracks.iter().find(|t| &t.path == path) {
                if !track.artist.trim().is_empty() {
                    artists.insert(track.artist.clone());
                }
                if !track.album.trim().is_empty() {
                    albums.insert(track.album.clone());
                }
            } else {
                // Fallback to parent dir/filename parsing if missing from current library
                if let Some(parent) = path.parent() {
                    if let Some(album_name) = parent.file_name().and_then(|f| f.to_str()) {
                        albums.insert(album_name.to_string());
                    }
                }
            }
        }
        
        UniqueStats {
            unique_tracks: unique_tracks_count,
            unique_artists: artists.len(),
            unique_albums: albums.len(),
        }
    })
}

pub fn get_combined_monthly_leaderboard() -> Vec<(String, f64, u32)> {
    get(|db| {
        let now = chrono::Local::now().naive_local().date();
        let this_month_prefix = now.format("%Y-%m").to_string();
        
        let mut artists_minutes: HashMap<String, f64> = HashMap::new();
        let mut artists_tracks: HashMap<String, u32> = HashMap::new();
        
        for (date_str, day) in &db.daily_buckets {
            if date_str.starts_with(&this_month_prefix) {
                for (artist, mins) in &day.artist_minutes {
                    *artists_minutes.entry(artist.clone()).or_default() += mins;
                }
                for (artist, count) in &day.artist_track_counts {
                    *artists_tracks.entry(artist.clone()).or_default() += count;
                }
            }
        }
        
        let mut combined: Vec<(String, f64, u32)> = artists_minutes.into_iter().map(|(name, mins)| {
            let count = artists_tracks.get(&name).cloned().unwrap_or(0);
            (name, mins, count)
        }).collect();
        
        combined.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        combined.truncate(5);
        combined
    })
}

pub fn get_combined_all_time_leaderboard() -> Vec<(String, f64, u32)> {
    get(|db| {
        let mut artists_minutes: HashMap<String, f64> = db.legacy_artist_minutes.clone();
        let mut artists_tracks: HashMap<String, u32> = db.legacy_artist_tracks.clone();
        
        for (_, day) in &db.daily_buckets {
            for (artist, mins) in &day.artist_minutes {
                *artists_minutes.entry(artist.clone()).or_default() += mins;
            }
            for (artist, count) in &day.artist_track_counts {
                *artists_tracks.entry(artist.clone()).or_default() += count;
            }
        }
        
        let mut combined: Vec<(String, f64, u32)> = artists_minutes.into_iter().map(|(name, mins)| {
            let count = artists_tracks.get(&name).cloned().unwrap_or(0);
            (name, mins, count)
        }).collect();
        
        combined.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        combined.truncate(TOP_N_BREAKDOWN);
        combined
    })
}

#[derive(Debug, Clone)]
pub struct RowStats {
    pub period_label: String,
    pub songs: u32,
    pub minutes: f64,
    pub top_genre: String,
    pub top_artist: String,
    pub longest_session: f64,
}

#[derive(Debug, Clone)]
pub struct PeriodBreakdown {
    pub period_label: String,
    pub total_minutes: f64,
    pub total_plays: u32,
    pub artist_minutes: Vec<(String, f64, u32)>,
    pub genre_minutes: Vec<(String, f64, u32)>,
    pub album_minutes: Vec<(String, f64, u32)>,
}

const TOP_N_BREAKDOWN: usize = 25;

pub fn get_period_breakdown(period_idx: usize, tracks: &[crate::library::models::Track]) -> PeriodBreakdown {
    get(|db| {
        let now = chrono::Local::now().naive_local().date();
        let today_str = now.format("%Y-%m-%d").to_string();
        let days_from_monday = now.weekday().num_days_from_monday();
        let monday = now - chrono::Duration::days(days_from_monday as i64);
        let this_month_prefix = now.format("%Y-%m").to_string();
        use chrono::Datelike;
        let this_year_prefix = now.year().to_string();

        let periods: Vec<(&str, Box<dyn Fn(&str) -> bool>)> = vec![
            ("Today", Box::new(move |d: &str| d == today_str)),
            ("This Week", Box::new(move |d: &str| {
                if let Some(date) = parse_date(d) {
                    date >= monday && date <= now
                } else { false }
            })),
            ("This Month", Box::new(move |d: &str| d.starts_with(&this_month_prefix))),
            ("This Year", Box::new(move |d: &str| d.starts_with(&this_year_prefix))),
            ("All-Time", Box::new(move |_d: &str| true)),
        ];

        let (label, filter) = &periods[period_idx];
        let mut total_minutes = 0.0;
        let mut total_plays = 0;
        let mut artist_minutes: HashMap<String, f64> = HashMap::new();
        let mut genre_minutes: HashMap<String, f64> = HashMap::new();
        let mut album_minutes: HashMap<String, f64> = HashMap::new();

        let mut artist_tracks_count: HashMap<String, u32> = HashMap::new();
        let mut genre_tracks_count: HashMap<String, u32> = HashMap::new();
        let mut album_tracks_count: HashMap<String, u32> = HashMap::new();

        if *label == "This Year" {
            let current_year = now.year() as u32;
            if let Some(yr_stats) = db.yearly_buckets.get(&current_year) {
                total_plays = yr_stats.track_play_count;
                total_minutes = yr_stats.total_minutes;
                artist_minutes = yr_stats.artist_minutes.clone();
                artist_tracks_count = yr_stats.artist_track_counts.clone();
                genre_minutes = yr_stats.genre_minutes.clone();
                genre_tracks_count = yr_stats.genre_track_counts.clone();
                album_minutes = yr_stats.album_minutes.clone();
                album_tracks_count = yr_stats.album_track_counts.clone();
            }
        } else if *label == "All-Time" && !db.yearly_buckets.is_empty() {
            total_plays = db.legacy_tracks;
            total_minutes = db.legacy_minutes;

            for yr_stats in db.yearly_buckets.values() {
                total_plays += yr_stats.track_play_count;
                total_minutes += yr_stats.total_minutes;
                for (a, m) in &yr_stats.artist_minutes {
                    *artist_minutes.entry(a.clone()).or_default() += m;
                }
                for (a, t) in &yr_stats.artist_track_counts {
                    *artist_tracks_count.entry(a.clone()).or_default() += t;
                }
                for (g, m) in &yr_stats.genre_minutes {
                    *genre_minutes.entry(g.clone()).or_default() += m;
                }
                for (g, t) in &yr_stats.genre_track_counts {
                    *genre_tracks_count.entry(g.clone()).or_default() += t;
                }
                for (al, m) in &yr_stats.album_minutes {
                    *album_minutes.entry(al.clone()).or_default() += m;
                }
                for (al, t) in &yr_stats.album_track_counts {
                    *album_tracks_count.entry(al.clone()).or_default() += t;
                }
            }
        } else if *label == "All-Time" {
            total_plays += db.legacy_tracks;
            total_minutes += db.legacy_minutes;
            for (a, m) in &db.legacy_artist_minutes {
                *artist_minutes.entry(a.clone()).or_default() += m;
            }
            for (a, t) in &db.legacy_artist_tracks {
                *artist_tracks_count.entry(a.clone()).or_default() += t;
            }
            for (g, m) in &db.legacy_genre_minutes {
                *genre_minutes.entry(g.clone()).or_default() += m;
            }
        }

        // BTreeMap for deterministic iteration order (fixes cycling)
        let mut artist_album_list: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for track in tracks {
            if !track.artist.is_empty() && !track.album.is_empty() {
                let clean = if track.album.trim().is_empty() { "Unknown".to_string() } else { track.album.trim().to_string() };
                artist_album_list.entry(track.artist.clone()).or_default().push(clean);
            }
        }
        // Deduplicate album lists
        for albums in artist_album_list.values_mut() {
            albums.sort();
            albums.dedup();
        }

        if *label != "This Year" && (*label != "All-Time" || db.yearly_buckets.is_empty()) {
            for (date_str, day) in &db.daily_buckets {
                if filter(date_str) {
                    total_plays += day.track_play_count;
                    total_minutes += day.total_minutes;
                    for (a, m) in &day.artist_minutes {
                        *artist_minutes.entry(a.clone()).or_default() += m;
                    }
                    for (a, t) in &day.artist_track_counts {
                        *artist_tracks_count.entry(a.clone()).or_default() += t;
                    }
                    if day.genre_minutes.is_empty() {
                        let mut artist_genre_counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
                        for track in tracks {
                            if !track.artist.is_empty() && !track.genre.is_empty() {
                                for g in track.genres() {
                                    let clean = if g.trim().is_empty() { "Unknown" } else { g.trim() };
                                    *artist_genre_counts
                                        .entry(track.artist.clone())
                                        .or_default()
                                        .entry(clean.to_string())
                                        .or_default() += 1;
                                }
                            }
                        }
                        for (a, m) in &day.artist_minutes {
                            if let Some(best_genre) = artist_genre_counts.get(a)
                                .and_then(|gmap| gmap.iter().max_by_key(|(_, count)| **count).map(|(g, _)| g))
                            {
                                *genre_minutes.entry(best_genre.clone()).or_default() += m;
                            }
                        }
                    } else {
                        for (g, m) in &day.genre_minutes {
                            *genre_minutes.entry(g.clone()).or_default() += m;
                        }
                    }
                    for (g, t) in &day.genre_track_counts {
                        *genre_tracks_count.entry(g.clone()).or_default() += t;
                    }
                    if day.album_minutes.is_empty() {
                        // Split artist minutes evenly across all albums for that artist
                        for (a, m) in &day.artist_minutes {
                            if let Some(albums) = artist_album_list.get(a) {
                                if !albums.is_empty() {
                                    let per_album = m / albums.len() as f64;
                                    for album in albums {
                                        *album_minutes.entry(album.clone()).or_default() += per_album;
                                    }
                                }
                            }
                        }
                    } else {
                        for (al, m) in &day.album_minutes {
                            *album_minutes.entry(al.clone()).or_default() += m;
                        }
                    }
                    for (al, t) in &day.album_track_counts {
                        *album_tracks_count.entry(al.clone()).or_default() += t;
                    }
                }
            }
        }

        if *label == "All-Time" && db.yearly_buckets.is_empty() {
            for (al, m) in &db.legacy_album_minutes {
                *album_minutes.entry(al.clone()).or_default() += m;
            }
            for (al, t) in &db.legacy_album_tracks {
                *album_tracks_count.entry(al.clone()).or_default() += t;
            }
        }

        let mut artist_list: Vec<(String, f64, u32)> = artist_minutes.into_iter()
            .map(|(name, mins)| {
                let count = artist_tracks_count.get(&name).cloned().unwrap_or(0);
                (name, mins, count)
            })
            .collect();
        artist_list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        artist_list.truncate(TOP_N_BREAKDOWN);
        let avg_song_mins: f64 = 4.0;
        let mut genre_list: Vec<(String, f64, u32)> = genre_minutes.into_iter()
            .map(|(name, mins)| {
                let count = genre_tracks_count.get(&name).cloned().unwrap_or(0);
                let estimated = if mins > 0.0 { (mins / avg_song_mins).ceil() as u32 } else { 0 };
                (name, mins, count.max(estimated))
            })
            .collect();
        genre_list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        genre_list.truncate(TOP_N_BREAKDOWN);
        let mut album_list: Vec<(String, f64, u32)> = album_minutes.into_iter()
            .map(|(name, mins)| {
                let count = album_tracks_count.get(&name).cloned().unwrap_or(0);
                let estimated = if mins > 0.0 { (mins / avg_song_mins).ceil() as u32 } else { 0 };
                (name, mins, count.max(estimated))
            })
            .collect();
        album_list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        album_list.truncate(TOP_N_BREAKDOWN);

        PeriodBreakdown {
            period_label: label.to_string(),
            total_minutes,
            total_plays,
            artist_minutes: artist_list,
            genre_minutes: genre_list,
            album_minutes: album_list,
        }
    })
}

// ── Song Breakdown (per-artist/album/genre) ──────────────────────────────────

#[derive(Debug, Clone)]
pub struct SongBreakdownItem {
    pub track_path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub play_count: u32,
}

pub fn get_song_breakdown(
    category: &str,
    name: &str,
    period_idx: usize,
    tracks: &[crate::library::models::Track],
) -> Vec<SongBreakdownItem> {
    get(|db| {
        let now = chrono::Local::now().naive_local().date();
        let today_str = now.format("%Y-%m-%d").to_string();
        let days_from_monday = now.weekday().num_days_from_monday();
        let monday = now - chrono::Duration::days(days_from_monday as i64);
        let this_month_prefix = now.format("%Y-%m").to_string();
        use chrono::Datelike;
        let this_year_prefix = now.year().to_string();

        let periods: Vec<(&str, Box<dyn Fn(&str) -> bool>)> = vec![
            ("Today", Box::new(move |d: &str| d == today_str)),
            ("This Week", Box::new(move |d: &str| {
                if let Some(date) = parse_date(d) { date >= monday && date <= now } else { false }
            })),
            ("This Month", Box::new(move |d: &str| d.starts_with(&this_month_prefix))),
            ("This Year", Box::new(move |d: &str| d.starts_with(&this_year_prefix))),
            ("All-Time", Box::new(move |_d: &str| true)),
        ];

        let mut items: Vec<SongBreakdownItem> = Vec::new();

        if period_idx == 3 {
            // "This Year": pull play counts from yearly_buckets
            let current_year = now.year() as u32;
            let mut path_plays = HashMap::new();
            if let Some(yr_stats) = db.yearly_buckets.get(&current_year) {
                path_plays = yr_stats.track_play_counts.clone();
            }

            // Build track lookup from library
            let mut track_map: HashMap<PathBuf, &crate::library::models::Track> = HashMap::new();
            for track in tracks {
                track_map.insert(track.path.clone(), track);
            }

            for (path, count) in path_plays {
                if let Some(track) = track_map.get(&path) {
                    let matches = match category {
                        "Artist" => track.artist == name,
                        "Album" => track.album == name,
                        "Genre" => track.genres().iter().any(|g| g.trim() == name),
                        _ => false,
                    };
                    if matches {
                        items.push(SongBreakdownItem {
                            track_path: path,
                            title: track.title.clone(),
                            artist: track.artist.clone(),
                            album: track.album.clone(),
                            play_count: count,
                        });
                    }
                }
            }
        } else if period_idx == 4 {
            let mut path_plays: HashMap<PathBuf, u32> = HashMap::new();
            if !db.yearly_buckets.is_empty() {
                for yr_stats in db.yearly_buckets.values() {
                    for (path, count) in &yr_stats.track_play_counts {
                        *path_plays.entry(path.clone()).or_default() += count;
                    }
                }
            }

            if !path_plays.is_empty() {
                // Build track lookup from library
                let mut track_map: HashMap<PathBuf, &crate::library::models::Track> = HashMap::new();
                for track in tracks {
                    track_map.insert(track.path.clone(), track);
                }

                for (path, count) in path_plays {
                    if let Some(track) = track_map.get(&path) {
                        let matches = match category {
                            "Artist" => track.artist == name,
                            "Album" => track.album == name,
                            "Genre" => track.genres().iter().any(|g| g.trim() == name),
                            _ => false,
                        };
                        if matches {
                            items.push(SongBreakdownItem {
                                track_path: path,
                                title: track.title.clone(),
                                artist: track.artist.clone(),
                                album: track.album.clone(),
                                play_count: count,
                            });
                        }
                    }
                }
            } else {
                // Fallback: pull play counts directly from tracks slice loaded from db.json
                for track in tracks {
                    if track.play_count > 0 {
                        let matches = match category {
                            "Artist" => track.artist == name,
                            "Album" => track.album == name,
                            "Genre" => track.genres().iter().any(|g| g.trim() == name),
                            _ => false,
                        };
                        if matches {
                            items.push(SongBreakdownItem {
                                track_path: track.path.clone(),
                                title: track.title.clone(),
                                artist: track.artist.clone(),
                                album: track.album.clone(),
                                play_count: track.play_count,
                            });
                        }
                    }
                }
            }
        } else {
            let (_label, filter) = &periods[period_idx];

            // Aggregate track_play_counts across filtered days
            let mut path_plays: HashMap<PathBuf, u32> = HashMap::new();
            for (date_str, day) in &db.daily_buckets {
                if filter(date_str) {
                    for (path, count) in &day.track_play_counts {
                        *path_plays.entry(path.clone()).or_default() += count;
                    }
                }
            }

            // Build track lookup from library
            let mut track_map: HashMap<PathBuf, &crate::library::models::Track> = HashMap::new();
            for track in tracks {
                track_map.insert(track.path.clone(), track);
            }

            for (path, count) in path_plays {
                if let Some(track) = track_map.get(&path) {
                    let matches = match category {
                        "Artist" => track.artist == name,
                        "Album" => track.album == name,
                        "Genre" => track.genres().iter().any(|g| g.trim() == name),
                        _ => false,
                    };
                    if matches {
                        items.push(SongBreakdownItem {
                            track_path: path,
                            title: track.title.clone(),
                            artist: track.artist.clone(),
                            album: track.album.clone(),
                            play_count: count,
                        });
                    }
                }
            }
        }

        // Sort by play_count descending, then alphabetically
        items.sort_by(|a, b| b.play_count.cmp(&a.play_count).then(a.title.cmp(&b.title)));
        items.truncate(100);
        items
    })
}

pub fn get_restructured_stats(tracks: &[crate::library::models::Track]) -> Vec<RowStats> {
    get(|db| {
        let now = chrono::Local::now().naive_local().date();
        let today_str = now.format("%Y-%m-%d").to_string();
        
        let days_from_monday = now.weekday().num_days_from_monday();
        let monday = now - chrono::Duration::days(days_from_monday as i64);
        
        let this_month_prefix = now.format("%Y-%m").to_string();
        
        // Build artist to genre mapping from the library tracks
        let mut artist_genre_counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for track in tracks {
            if !track.artist.is_empty() && !track.genre.is_empty() {
                for g in track.genres() {
                    let clean = if g.trim().is_empty() { "Unknown" } else { g.trim() };
                    *artist_genre_counts
                        .entry(track.artist.clone())
                        .or_default()
                        .entry(clean.to_string())
                        .or_default() += 1;
                }
            }
        }
        
        let mut artist_to_genre: HashMap<String, String> = HashMap::new();
        for (artist, genres_map) in artist_genre_counts {
            if let Some(best_genre) = genres_map.into_iter()
                .max_by_key(|(_, count)| *count)
                .map(|(genre, _)| genre) {
                artist_to_genre.insert(artist, best_genre);
            }
        }
        
        let periods = vec![
            ("Today".to_string(), Box::new(move |d: &str| d == today_str) as Box<dyn Fn(&str) -> bool>),
            ("This Week".to_string(), Box::new(move |d: &str| {
                if let Some(date) = parse_date(d) {
                    date >= monday && date <= now
                } else {
                    false
                }
            })),
            ("This Month".to_string(), Box::new(move |d: &str| d.starts_with(&this_month_prefix))),
            ("All-Time".to_string(), Box::new(move |_d: &str| true)),
        ];
        
        let mut rows = Vec::new();
        
        for (label, filter) in periods {
            let mut songs = 0;
            let mut minutes = 0.0;
            let mut longest_session = 0.0;
            let mut artists: HashMap<String, f64> = HashMap::new();
            let mut genres: HashMap<String, f64> = HashMap::new();
            
            if label == "All-Time" && !db.yearly_buckets.is_empty() {
                songs += db.legacy_tracks;
                minutes += db.legacy_minutes;
                for yr in db.yearly_buckets.values() {
                    songs += yr.track_play_count;
                    minutes += yr.total_minutes;
                    for (a, m) in &yr.artist_minutes {
                        *artists.entry(a.clone()).or_default() += m;
                    }
                    for (g, m) in &yr.genre_minutes {
                        *genres.entry(g.clone()).or_default() += m;
                    }
                }
                for day in db.daily_buckets.values() {
                    if day.longest_session_minutes > longest_session {
                        longest_session = day.longest_session_minutes;
                    }
                }
            } else {
                if label == "All-Time" {
                    songs += db.legacy_tracks;
                    minutes += db.legacy_minutes;
                    for (a, m) in &db.legacy_artist_minutes {
                        *artists.entry(a.clone()).or_default() += m;
                        if let Some(g) = artist_to_genre.get(a) {
                            *genres.entry(g.clone()).or_default() += m;
                        }
                    }
                }
                
                for (date_str, day) in &db.daily_buckets {
                    if filter(date_str) {
                        songs += day.track_play_count;
                        minutes += day.total_minutes;
                        if day.longest_session_minutes > longest_session {
                            longest_session = day.longest_session_minutes;
                        }
                        for (a, m) in &day.artist_minutes {
                            *artists.entry(a.clone()).or_default() += m;
                        }
                        if day.genre_minutes.is_empty() {
                            for (a, m) in &day.artist_minutes {
                                if let Some(g) = artist_to_genre.get(a) {
                                    *genres.entry(g.clone()).or_default() += m;
                                }
                            }
                        } else {
                            for (g, m) in &day.genre_minutes {
                                *genres.entry(g.clone()).or_default() += m;
                            }
                        }
                    }
                }
            }
            
            let top_artist = artists.into_iter()
                .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(name, _)| name)
                .unwrap_or_else(|| "-".to_string());
                
            let top_genre = genres.into_iter()
                .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(name, _)| name)
                .unwrap_or_else(|| "-".to_string());
                
            rows.push(RowStats {
                period_label: label,
                songs,
                minutes,
                top_genre,
                top_artist,
                longest_session,
            });
        }
        
        rows
    })
}

pub fn detect_all_time_rank_changes(db: &mut StatsDb) {
    let now_dt = chrono::Local::now();
    let now = now_dt.timestamp();
    let date_str = now_dt.format("%Y-%m-%d").to_string();

    // 1. Calculate All-Time Artist minutes & sort
    let mut artist_minutes = db.legacy_artist_minutes.clone();
    for day in db.daily_buckets.values() {
        for (a, m) in &day.artist_minutes {
            *artist_minutes.entry(a.clone()).or_default() += m;
        }
    }
    let mut sorted_artists: Vec<(String, f64)> = artist_minutes.into_iter().collect();
    sorted_artists.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut new_artist_ranks = HashMap::new();
    for (idx, (name, _)) in sorted_artists.iter().enumerate() {
        new_artist_ranks.insert(name.clone(), idx + 1);
    }

    // Compare and record changes for Artists
    if !db.previous_artist_ranks.is_empty() {
        for (name, &new_rank) in &new_artist_ranks {
            if let Some(&old_rank) = db.previous_artist_ranks.get(name) {
                if new_rank < old_rank {
                    db.artist_rank_changes.insert(name.clone(), RankChange {
                        direction: "up".to_string(),
                        timestamp: now,
                        date: date_str.clone(),
                    });
                    db.viewed_rank_changes.remove(name);
                } else if new_rank > old_rank {
                    db.artist_rank_changes.insert(name.clone(), RankChange {
                        direction: "down".to_string(),
                        timestamp: now,
                        date: date_str.clone(),
                    });
                    db.viewed_rank_changes.remove(name);
                }
            }
        }
    }
    db.previous_artist_ranks = new_artist_ranks;

    // 2. Calculate All-Time Album minutes & sort
    let mut album_minutes = db.legacy_album_minutes.clone();
    for day in db.daily_buckets.values() {
        for (a, m) in &day.album_minutes {
            *album_minutes.entry(a.clone()).or_default() += m;
        }
    }
    let mut sorted_albums: Vec<(String, f64)> = album_minutes.into_iter().collect();
    sorted_albums.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut new_album_ranks = HashMap::new();
    for (idx, (name, _)) in sorted_albums.iter().enumerate() {
        new_album_ranks.insert(name.clone(), idx + 1);
    }

    // Compare and record changes for Albums
    if !db.previous_album_ranks.is_empty() {
        for (name, &new_rank) in &new_album_ranks {
            if let Some(&old_rank) = db.previous_album_ranks.get(name) {
                if new_rank < old_rank {
                    db.album_rank_changes.insert(name.clone(), RankChange {
                        direction: "up".to_string(),
                        timestamp: now,
                        date: date_str.clone(),
                    });
                    db.viewed_rank_changes.remove(name);
                } else if new_rank > old_rank {
                    db.album_rank_changes.insert(name.clone(), RankChange {
                        direction: "down".to_string(),
                        timestamp: now,
                        date: date_str.clone(),
                    });
                    db.viewed_rank_changes.remove(name);
                }
            }
        }
    }
    db.previous_album_ranks = new_album_ranks;

    // 3. Calculate All-Time Genre minutes & sort
    let mut genre_minutes = db.legacy_genre_minutes.clone();
    for day in db.daily_buckets.values() {
        for (g, m) in &day.genre_minutes {
            *genre_minutes.entry(g.clone()).or_default() += m;
        }
    }
    let mut sorted_genres: Vec<(String, f64)> = genre_minutes.into_iter().collect();
    sorted_genres.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut new_genre_ranks = HashMap::new();
    for (idx, (name, _)) in sorted_genres.iter().enumerate() {
        new_genre_ranks.insert(name.clone(), idx + 1);
    }

    // Compare and record changes for Genres
    if !db.previous_genre_ranks.is_empty() {
        for (name, &new_rank) in &new_genre_ranks {
            if let Some(&old_rank) = db.previous_genre_ranks.get(name) {
                if new_rank < old_rank {
                    db.genre_rank_changes.insert(name.clone(), RankChange {
                        direction: "up".to_string(),
                        timestamp: now,
                        date: date_str.clone(),
                    });
                    db.viewed_rank_changes.remove(name);
                } else if new_rank > old_rank {
                    db.genre_rank_changes.insert(name.clone(), RankChange {
                        direction: "down".to_string(),
                        timestamp: now,
                        date: date_str.clone(),
                    });
                    db.viewed_rank_changes.remove(name);
                }
            }
        }
    }
    db.previous_genre_ranks = new_genre_ranks;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prune_old_buckets_does_not_duplicate_legacy_totals() {
        let mut db = StatsDb::default();
        let old_date = "2026-07-01".to_string();
        let mut old_day = DayStats {
            total_minutes: 60.0,
            track_play_count: 15,
            ..Default::default()
        };
        old_day.artist_minutes.insert("Radiohead".to_string(), 60.0);
        old_day.artist_track_counts.insert("Radiohead".to_string(), 15);
        old_day.track_play_counts.insert(PathBuf::from("/music/radiohead/creep.opus"), 15);

        db.daily_buckets.insert(old_date.clone(), old_day);

        let cutoff = chrono::NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        prune_old_buckets_internal(&mut db, cutoff);

        // legacy_tracks and legacy_minutes should NOT be incremented because the day retains them
        assert_eq!(db.legacy_tracks, 0);
        assert_eq!(db.legacy_minutes, 0.0);

        // legacy_artist_* SHOULD be populated because the day clears them
        assert_eq!(db.legacy_artist_minutes.get("Radiohead"), Some(&60.0));
        assert_eq!(db.legacy_artist_tracks.get("Radiohead"), Some(&15));

        // The day bucket should still exist with total_minutes and track_play_count intact for streak logic
        let bucket = db.daily_buckets.get(&old_date).expect("day bucket retained");
        assert_eq!(bucket.total_minutes, 60.0);
        assert_eq!(bucket.track_play_count, 15);
        assert!(bucket.artist_minutes.is_empty());
        assert!(bucket.track_play_counts.is_empty());
    }

    #[test]
    fn test_all_time_matches_this_year_when_single_year() {
        let mut db = StatsDb::default();
        let current_year = 2026;
        let mut yr = YearlyStats {
            total_minutes: 500.0,
            track_play_count: 100,
            ..Default::default()
        };
        yr.artist_minutes.insert("Pink Floyd".to_string(), 500.0);
        yr.artist_track_counts.insert("Pink Floyd".to_string(), 100);
        yr.album_minutes.insert("The Wall".to_string(), 500.0);
        yr.album_track_counts.insert("The Wall".to_string(), 100);
        yr.genre_minutes.insert("Rock".to_string(), 500.0);
        yr.genre_track_counts.insert("Rock".to_string(), 100);
        yr.track_play_counts.insert(PathBuf::from("/music/pink_floyd/comfortably_numb.opus"), 100);

        db.yearly_buckets.insert(current_year, yr);

        // Put legacy artist minutes to simulate leftover pruned bucket state
        db.legacy_artist_minutes.insert("Pink Floyd".to_string(), 250.0);
        db.legacy_artist_tracks.insert("Pink Floyd".to_string(), 50);

        // Simulate All-Time and This Year period breakdown calculation
        let mut all_time_plays = db.legacy_tracks;
        let mut all_time_mins = db.legacy_minutes;
        let mut all_time_artist_mins: HashMap<String, f64> = HashMap::new();
        let mut all_time_artist_counts: HashMap<String, u32> = HashMap::new();

        for y in db.yearly_buckets.values() {
            all_time_plays += y.track_play_count;
            all_time_mins += y.total_minutes;
            for (a, m) in &y.artist_minutes {
                *all_time_artist_mins.entry(a.clone()).or_default() += m;
            }
            for (a, t) in &y.artist_track_counts {
                *all_time_artist_counts.entry(a.clone()).or_default() += t;
            }
        }

        let this_year_stats = db.yearly_buckets.get(&current_year).unwrap();
        assert_eq!(all_time_plays, this_year_stats.track_play_count);
        assert_eq!(all_time_mins, this_year_stats.total_minutes);
        assert_eq!(all_time_artist_mins.get("Pink Floyd"), this_year_stats.artist_minutes.get("Pink Floyd"));
        assert_eq!(all_time_artist_counts.get("Pink Floyd"), this_year_stats.artist_track_counts.get("Pink Floyd"));
    }
}


