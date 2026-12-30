use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::library::models::Track;
use crate::stats::StatsDb;
use crate::ui::theme::Palette;

pub const MIN_WRAPPED_MINUTES: f64 = 15.0;
pub const MIN_WRAPPED_PLAYS: u32 = 5;
pub const WRAPPED_SLIDE_COUNT: usize = 18;
pub const WRAPPED_SNAPSHOT_VERSION: u32 = 6;

/// Computes the researched chorus/hook start timestamp for Wrapped previews.
/// MIR / Billboard Hot 100 analyses show the first chorus hits around 20–25% into
/// commercial pop/rock tracks (~30–50s on a 3:20 song). Starting at 25% (clamped
/// to 20s..=75s, or 0s for short tracks < 45s) drops right into the hook.
pub fn wrapped_hook_start_offset(duration: std::time::Duration) -> std::time::Duration {
    let secs = duration.as_secs_f64();
    if secs < 45.0 {
        return std::time::Duration::ZERO;
    }
    let target = (secs * 0.25).clamp(20.0, 75.0).min((secs - 15.0).max(0.0));
    std::time::Duration::from_secs_f64(target)
}

// ── Snapshot Data Models ─────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct WrappedTrack {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub play_count: u32,
    pub estimated_minutes: f64,
    pub year: Option<u32>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct WrappedArtist {
    pub name: String,
    pub minutes: f64,
    pub plays: u32,
    pub share_pct: f32,
    pub top_track_title: Option<String>,
    pub top_track_path: Option<PathBuf>,
    /// Distinct track chosen for countdown playback so it doesn't repeat Top Songs / Top Albums.
    pub preview_track_title: Option<String>,
    pub preview_track_path: Option<PathBuf>,
    /// Up to 4 distinct album sample track paths for rendering an artist album collage.
    pub album_cover_paths: Vec<PathBuf>,
    pub highest_tier: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct WrappedAlbum {
    pub name: String,
    pub artist: String,
    pub minutes: f64,
    pub plays: u32,
    pub sample_track_title: Option<String>,
    pub sample_track_path: Option<PathBuf>,
    /// Distinct track chosen for countdown playback so it doesn't repeat Top Songs.
    pub preview_track_title: Option<String>,
    pub preview_track_path: Option<PathBuf>,
    pub highest_tier: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct WrappedGenre {
    pub name: String,
    pub minutes: f64,
    pub plays: u32,
    pub share_pct: f32,
    pub highest_tier: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct WrappedTrophy {
    pub entity_type: String,
    pub entity_name: String,
    pub tier: String,
    pub plays: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct SeasonSummary {
    pub season_name: String,
    pub top_artist: String,
    pub top_genre: String,
    pub minutes: f64,
    pub sample_track_path: Option<PathBuf>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct ListenerArchetype {
    pub kind_id: String,
    pub title: String,
    pub subtitle: String,
    pub tagline: String,
    pub traits: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct YearOverYearDelta {
    pub prev_year: u32,
    pub minutes_delta_pct: f64,
    pub plays_delta_pct: f64,
    pub prev_top_artist: Option<String>,
    pub new_top_artist: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct GenreDeepDive {
    pub top_genre_name: String,
    pub top_genre_top_artist: Option<String>,
    pub top_genre_top_track: Option<String>,
    pub niche_genre: Option<(String, u32)>,
    pub sub_genres: Vec<String>,
    pub crossover_tracks_count: usize,
    pub diversity_score: u32,
    pub diversity_label: String,
    pub sonic_vibe_title: String,
    pub sonic_vibe_desc: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct ListeningHabits {
    pub library_total_tracks: usize,
    pub library_coverage_pct: f32,
    pub one_hit_wonders: usize,
    pub avg_track_length_secs: u32,
    pub obsession_multiplier: f32,
    pub top_artist_unique_tracks: usize,
    pub top_artist_unique_albums: usize,
    pub album_commitment_avg: f32,
    pub weekend_share_pct: f32,
    /// Clear breakdown of listening time: Top 5 Artists vs Regular (#6-#15) vs Deep Cuts (#16+)
    pub top5_artists_pct: f32,
    pub mid_artists_pct: f32,
    pub deep_cuts_pct: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct MusicalAgeProfile {
    /// Estimated listening age using the reminiscence bump (formative age ~19)
    pub musical_age: u32,
    /// Center release year of the dominant 5-year music window (e.g. 1994)
    pub dominant_era_year: u32,
    /// Start year of the dominant 5-year span (e.g. 1992)
    pub window_start_year: u32,
    /// End year of the dominant 5-year span (e.g. 1996)
    pub window_end_year: u32,
    /// Playful era identity title (e.g. "90s CD-Binder Kid")
    pub era_persona: String,
    /// Crisp reminiscence-bump explanation
    pub era_blurb: String,
    /// Total year span between oldest and newest track played
    pub history_span_years: u32,
    /// Per-year play histogram (sorted by year) for fine-grained timeline visualization
    pub release_year_plays: Vec<(u32, u32)>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct WrappedSnapshot {
    pub snapshot_version: u32,
    pub year: u32,
    pub total_minutes: f64,
    pub total_plays: u32,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub unique_albums: usize,
    pub unique_genres: usize,

    pub active_days: u32,
    pub days_in_year: u32,
    pub longest_streak_days: u32,
    pub longest_session_minutes: f64,
    pub longest_session_date: Option<String>,
    pub biggest_day_minutes: f64,
    pub biggest_day_plays: u32,
    pub biggest_day_date: Option<String>,

    pub monthly_minutes: [f64; 12],
    pub weekday_minutes: [f64; 7], // 0 = Mon .. 6 = Sun
    pub daily_minutes: Vec<(u32, f64)>, // (ordinal 1..=366, minutes)
    pub hourly_minutes: Vec<f64>,       // 24 buckets when available (2027+)
    pub seasonal_top: Vec<SeasonSummary>,

    pub top_tracks: Vec<WrappedTrack>,
    pub top_artists: Vec<WrappedArtist>,
    pub top_albums: Vec<WrappedAlbum>,
    pub top_genres: Vec<WrappedGenre>,

    pub decade_breakdown: Vec<(u32, u32)>, // (decade e.g. 1990, plays)
    pub avg_release_year: Option<u32>,
    pub oldest_track: Option<(String, String, u32)>, // (title, artist, year)
    pub newest_track: Option<(String, String, u32)>,

    pub trophies_this_year: Vec<WrappedTrophy>,
    pub total_trophies_this_year: usize,

    pub archetype: ListenerArchetype,
    pub yoy_delta: Option<YearOverYearDelta>,

    pub first_track: Option<WrappedTrack>,
    pub last_track: Option<WrappedTrack>,

    pub genre_deep_dive: GenreDeepDive,
    pub habits: ListeningHabits,
    pub musical_age: Option<MusicalAgeProfile>,
}

/// Lightweight preview item for the Settings > Wrapped archive list.
#[derive(Debug, Clone)]
pub struct WrappedYearOverview {
    pub year: u32,
    pub total_minutes: f64,
    pub total_plays: u32,
    pub top_artist: Option<String>,
    pub top_track: Option<String>,
    pub has_snapshot: bool,
}

// ── Calendar & Availability Rules ────────────────────────────────────────────

static SIM_DAY_OFFSET: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Returns true when the test-environment countdown simulator env flag is enabled.
pub fn is_countdown_sim_enabled() -> bool {
    matches!(
        std::env::var("OMATUNES_WRAPPED_COUNTDOWN_SIM").as_deref(),
        Ok("1" | "true" | "TRUE" | "yes")
    )
}

/// Advances the simulated calendar day by +1 (used only in isolated test simulations).
pub fn advance_sim_day() {
    SIM_DAY_OFFSET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Represents the 5-day countdown window leading up to New Year's Day (Dec 27–31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrappedCountdown {
    /// The year being wrapped (e.g. `2026` during Dec 27–31, 2026).
    pub target_year: u32,
    /// `5` on Dec 27, `4` on Dec 28, `3` on Dec 29, `2` on Dec 30, `1` on Dec 31.
    pub days_remaining: u32,
}

/// Returns the local calendar date, honoring `OMATUNES_DATE_OVERRIDE=YYYY-MM-DD`
/// and any active test-environment simulation day offset.
pub fn effective_today() -> NaiveDate {
    let base = if let Ok(raw) = std::env::var("OMATUNES_DATE_OVERRIDE") {
        if let Ok(parsed) = NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d") {
            parsed
        } else {
            chrono::Local::now().naive_local().date()
        }
    } else {
        chrono::Local::now().naive_local().date()
    };
    let offset = SIM_DAY_OFFSET.load(std::sync::atomic::Ordering::Relaxed);
    if offset != 0 {
        base + chrono::Duration::days(offset)
    } else {
        base
    }
}

pub fn is_leap_year(year: u32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn year_meets_threshold(db: &StatsDb, year: u32) -> bool {
    if let Some(snap) = db.wrapped_snapshots.get(&year) {
        if snap.total_minutes >= MIN_WRAPPED_MINUTES || snap.total_plays >= MIN_WRAPPED_PLAYS {
            return true;
        }
    }
    if let Some(yr) = db.yearly_buckets.get(&year) {
        if yr.total_minutes >= MIN_WRAPPED_MINUTES || yr.track_play_count >= MIN_WRAPPED_PLAYS {
            return true;
        }
    }
    let prefix = format!("{year}-");
    let mut mins = 0.0;
    let mut plays = 0u32;
    for (k, d) in &db.daily_buckets {
        if k.starts_with(&prefix) {
            mins += d.total_minutes;
            plays += d.track_play_count;
        }
    }
    mins >= MIN_WRAPPED_MINUTES || plays >= MIN_WRAPPED_PLAYS
}

/// Completed calendar years (`year < today.year()`) that have enough stats data
/// to build a Wrapped report, sorted descending (most recent year first).
pub fn available_completed_years(db: &StatsDb, today: NaiveDate) -> Vec<u32> {
    let current_year = today.year() as u32;
    let mut candidate_years: BTreeMap<u32, ()> = BTreeMap::new();

    for &y in db.yearly_buckets.keys() {
        if y < current_year {
            candidate_years.insert(y, ());
        }
    }
    for &y in db.wrapped_snapshots.keys() {
        if y < current_year {
            candidate_years.insert(y, ());
        }
    }
    for date_str in db.daily_buckets.keys() {
        if let Some(yr_str) = date_str.get(0..4) {
            if let Ok(y) = yr_str.parse::<u32>() {
                if y < current_year {
                    candidate_years.insert(y, ());
                }
            }
        }
    }

    let mut result: Vec<u32> = candidate_years
        .into_keys()
        .filter(|&y| year_meets_threshold(db, y))
        .collect();
    result.sort_by(|a, b| b.cmp(a));
    result
}

/// Returns `Some(WrappedCountdown)` during the 5 days before New Year's Day
/// (Dec 27 = 5 days to go .. Dec 31 = 1 day to go) when the current year has
/// eligible listening stats to wrap.
pub fn active_countdown(db: &StatsDb, today: NaiveDate) -> Option<WrappedCountdown> {
    if today.month() != 12 || today.day() < 27 {
        return None;
    }
    let year = today.year().max(0) as u32;
    if year == 0 || !year_meets_threshold(db, year) {
        return None;
    }
    // Dec 27 -> 5, Dec 28 -> 4, Dec 29 -> 3, Dec 30 -> 2, Dec 31 -> 1
    let days_remaining = 32u32.saturating_sub(today.day()).clamp(1, 5);
    Some(WrappedCountdown {
        target_year: year,
        days_remaining,
    })
}

/// Returns `Some(WrappedCountdown)` on the user's very first launch during Dec 27–31
/// (once per year, when `show_wrapped_on_new_year` is enabled). After that, it
/// remains quietly as the bottom-right corner countdown button.
pub fn should_auto_present_countdown(
    db: &StatsDb,
    cfg: &Config,
    today: NaiveDate,
) -> Option<WrappedCountdown> {
    if !cfg.show_wrapped_on_new_year {
        return None;
    }
    let cd = active_countdown(db, today)?;
    if cfg.last_wrapped_countdown_shown_year == Some(cd.target_year) {
        return None;
    }
    Some(cd)
}

/// Canonical calendar-day key (`YYYY-MM-DD`) stored when a countdown teaser is opened.
pub fn countdown_day_key(today: NaiveDate) -> String {
    today.format("%Y-%m-%d").to_string()
}

/// True when a pre-Wrapped countdown is active for `today` and that day's
/// teaser has not yet been opened, so the corner gift should pulse.
pub fn wrapped_countdown_is_unseen(
    cfg: &Config,
    countdown: Option<WrappedCountdown>,
    today: NaiveDate,
) -> bool {
    if countdown.is_none() {
        return false;
    }
    let today_key = countdown_day_key(today);
    cfg.last_wrapped_countdown_viewed_day.as_deref() != Some(today_key.as_str())
}

/// Slow sinusoidal pulse intensity for the countdown gift icon: `0.0` at the
/// trough, `1.0` at the peak, driven by a 33 ms tick (~2.5 s full cycle).
pub fn countdown_pulse_intensity(tick: u32) -> f32 {
    const CYCLE_SECONDS: f32 = 2.5;
    const TICK_SECONDS: f32 = 0.033;
    let phase = tick as f32 * TICK_SECONDS * std::f32::consts::TAU / CYCLE_SECONDS;
    0.5 - 0.5 * phase.cos()
}

/// Returns `Some(prev_year)` during the first two weeks of January (Jan 1–14)
/// when the just-finished calendar year has eligible listening stats.
pub fn active_january_banner_year(db: &StatsDb, today: NaiveDate) -> Option<u32> {
    if today.month() != 1 || today.day() > 14 {
        return None;
    }
    let prev_year = (today.year() - 1).max(0) as u32;
    if prev_year == 0 {
        return None;
    }
    if year_meets_threshold(db, prev_year) {
        Some(prev_year)
    } else {
        None
    }
}

/// Returns `Some(prev_year)` if Wrapped should automatically open for the user
/// (New Year's Day through Jan 14, once per year, when enabled in Settings).
pub fn should_auto_present_wrapped(db: &StatsDb, cfg: &Config, today: NaiveDate) -> Option<u32> {
    if !cfg.show_wrapped_on_new_year {
        return None;
    }
    let year = active_january_banner_year(db, today)?;
    if cfg.last_wrapped_auto_shown_year == Some(year) {
        return None;
    }
    Some(year)
}

/// Lightweight overview list for Settings > Wrapped archive.
pub fn get_year_overviews(all_tracks: &[Track]) -> Vec<WrappedYearOverview> {
    let today = effective_today();
    crate::stats::get(|db| {
        let years = available_completed_years(db, today);
        let mut track_map: HashMap<&Path, &Track> = HashMap::new();
        for t in all_tracks {
            track_map.insert(t.path.as_path(), t);
        }

        years
            .into_iter()
            .map(|year| {
                if let Some(snap) = db.wrapped_snapshots.get(&year) {
                    return WrappedYearOverview {
                        year,
                        total_minutes: snap.total_minutes,
                        total_plays: snap.total_plays,
                        top_artist: snap.top_artists.first().map(|a| a.name.clone()),
                        top_track: snap.top_tracks.first().map(|t| t.title.clone()),
                        has_snapshot: true,
                    };
                }

                if let Some(yr) = db.yearly_buckets.get(&year) {
                    let top_artist = yr
                        .artist_minutes
                        .iter()
                        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                        .map(|(k, _)| k.clone());
                    let top_track = yr
                        .track_play_counts
                        .iter()
                        .max_by_key(|(_, c)| **c)
                        .map(|(p, _)| {
                            track_map
                                .get(p.as_path())
                                .map(|t| t.title.clone())
                                .unwrap_or_else(|| fallback_title_from_path(p))
                        });
                    return WrappedYearOverview {
                        year,
                        total_minutes: yr.total_minutes,
                        total_plays: yr.track_play_count,
                        top_artist,
                        top_track,
                        has_snapshot: false,
                    };
                }

                let prefix = format!("{year}-");
                let mut mins = 0.0;
                let mut plays = 0u32;
                for (k, d) in &db.daily_buckets {
                    if k.starts_with(&prefix) {
                        mins += d.total_minutes;
                        plays += d.track_play_count;
                    }
                }
                WrappedYearOverview {
                    year,
                    total_minutes: mins,
                    total_plays: plays,
                    top_artist: None,
                    top_track: None,
                    has_snapshot: false,
                }
            })
            .collect()
    })
}

// ── Snapshot Construction ────────────────────────────────────────────────────

fn fallback_title_from_path(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Track")
        .to_string()
}

fn fallback_album_from_path(path: &Path) -> String {
    path.parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Album")
        .to_string()
}

fn highest_tier_for(entity_type: &str, play_count: u32) -> Option<String> {
    crate::stats::get_earned_tiers(entity_type, play_count)
        .last()
        .map(|s| (*s).to_string())
}

pub fn build_snapshot_from_db(db: &StatsDb, year: u32, all_tracks: &[Track]) -> Option<WrappedSnapshot> {
    if !year_meets_threshold(db, year) {
        return None;
    }

    let mut track_by_path: HashMap<&Path, &Track> = HashMap::with_capacity(all_tracks.len());
    let mut artist_sample_path: HashMap<&str, PathBuf> = HashMap::new();
    let mut album_meta: HashMap<&str, (String, PathBuf)> = HashMap::new();

    for t in all_tracks {
        track_by_path.insert(t.path.as_path(), t);
        if !t.artist.trim().is_empty() {
            artist_sample_path
                .entry(t.artist.as_str())
                .or_insert_with(|| t.path.clone());
        }
        if !t.album.trim().is_empty() {
            album_meta
                .entry(t.album.as_str())
                .or_insert_with(|| (t.artist.clone(), t.path.clone()));
        }
    }

    // 1. Daily calendar stats for `year`
    let prefix = format!("{year}-");
    let mut monthly_minutes = [0.0f64; 12];
    let mut weekday_minutes = [0.0f64; 7];
    let mut daily_minutes: Vec<(u32, f64)> = Vec::new();
    let mut active_dates: Vec<NaiveDate> = Vec::new();
    let mut longest_session_minutes = 0.0f64;
    let mut longest_session_date: Option<String> = None;
    let mut biggest_day_minutes = 0.0f64;
    let mut biggest_day_plays = 0u32;
    let mut biggest_day_date: Option<String> = None;
    let mut daily_total_minutes = 0.0f64;
    let mut daily_total_plays = 0u32;

    for (date_str, day) in &db.daily_buckets {
        if !date_str.starts_with(&prefix) {
            continue;
        }
        if let Ok(date) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
            let mins = day.total_minutes.max(0.0);
            daily_total_minutes += mins;
            daily_total_plays += day.track_play_count;
            let month_idx = (date.month().saturating_sub(1) as usize).min(11);
            monthly_minutes[month_idx] += mins;
            let wd_idx = date.weekday().num_days_from_monday() as usize;
            weekday_minutes[wd_idx.min(6)] += mins;

            if mins > 0.0 || day.track_play_count > 0 {
                daily_minutes.push((date.ordinal(), mins));
                active_dates.push(date);
            }
            if day.longest_session_minutes > longest_session_minutes {
                longest_session_minutes = day.longest_session_minutes;
                longest_session_date = Some(date_str.clone());
            }
            if mins > biggest_day_minutes {
                biggest_day_minutes = mins;
                biggest_day_plays = day.track_play_count;
                biggest_day_date = Some(date_str.clone());
            }
        }
    }
    daily_minutes.sort_by_key(|(ord, _)| *ord);
    active_dates.sort();
    active_dates.dedup();

    let active_days = active_dates.len() as u32;
    let mut longest_streak_days = 0u32;
    let mut current_run = 0u32;
    let mut prev_date: Option<NaiveDate> = None;
    for d in &active_dates {
        match prev_date {
            Some(prev) if *d == prev + chrono::Duration::days(1) => current_run += 1,
            _ => current_run = 1,
        }
        if current_run > longest_streak_days {
            longest_streak_days = current_run;
        }
        prev_date = Some(*d);
    }

    // 2. Pull yearly bucket (or fallback to daily sum if absent)
    let yr_opt = db.yearly_buckets.get(&year);
    let total_minutes = yr_opt
        .map(|y| y.total_minutes.max(daily_total_minutes))
        .unwrap_or(daily_total_minutes);
    let total_plays = yr_opt
        .map(|y| y.track_play_count.max(daily_total_plays))
        .unwrap_or(daily_total_plays);

    if let Some(yr) = yr_opt {
        if yr.longest_session_minutes > longest_session_minutes {
            longest_session_minutes = yr.longest_session_minutes;
        }
    }

    // 3. Top Tracks (store up to 100 for Top 100 playlist creation)
    let mut top_tracks: Vec<WrappedTrack> = Vec::new();
    let mut artist_top_track: HashMap<String, (String, PathBuf, u32)> = HashMap::new();
    let mut album_top_track: HashMap<String, (String, String, PathBuf, u32)> = HashMap::new();
    let mut artist_unique_tracks: HashMap<String, std::collections::HashSet<PathBuf>> = HashMap::new();
    let mut artist_unique_albums: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
    let mut album_unique_tracks: HashMap<String, std::collections::HashSet<PathBuf>> = HashMap::new();
    let mut genre_artist_plays: HashMap<String, HashMap<String, u32>> = HashMap::new();
    let mut genre_track_plays: HashMap<String, (String, u32)> = HashMap::new();
    let mut decade_counts: BTreeMap<u32, u32> = BTreeMap::new();
    let mut release_year_counts: BTreeMap<u32, u32> = BTreeMap::new();
    let mut year_weighted_sum: u64 = 0;
    let mut year_weight_total: u64 = 0;
    let mut oldest_track: Option<(String, String, u32)> = None;
    let mut newest_track: Option<(String, String, u32)> = None;
    let mut one_hit_wonders: usize = 0;
    let mut crossover_tracks_count: usize = 0;
    let mut weighted_duration_secs: f64 = 0.0;
    let mut weighted_duration_plays: u64 = 0;

    if let Some(yr) = yr_opt {
        for (path, &plays) in &yr.track_play_counts {
            if plays == 0 {
                continue;
            }
            if plays == 1 {
                one_hit_wonders += 1;
            }
            let (title, artist, album, duration_mins, release_year, track_genres) =
                if let Some(t) = track_by_path.get(path.as_path()) {
                    let dur_s = t.duration.as_secs_f64().max(30.0);
                    let dur_m = dur_s / 60.0;
                    weighted_duration_secs += dur_s * plays as f64;
                    weighted_duration_plays += plays as u64;
                    let g_list: Vec<String> = if t.genre.contains("; ") {
                        t.genre
                            .split("; ")
                            .map(|g| g.trim().to_string())
                            .filter(|g| !g.is_empty() && g != "Unknown")
                            .collect()
                    } else if !t.genre.trim().is_empty() && t.genre.trim() != "Unknown" {
                        vec![t.genre.trim().to_string()]
                    } else {
                        Vec::new()
                    };
                    if g_list.len() > 1 {
                        crossover_tracks_count += 1;
                    }
                    (
                        t.title.clone(),
                        t.artist.clone(),
                        t.album.clone(),
                        dur_m,
                        t.year,
                        g_list,
                    )
                } else {
                    (
                        fallback_title_from_path(path),
                        "Unknown Artist".to_string(),
                        fallback_album_from_path(path),
                        3.5,
                        None,
                        Vec::new(),
                    )
                };

            if !artist.trim().is_empty() && artist != "Unknown Artist" {
                artist_unique_tracks
                    .entry(artist.clone())
                    .or_default()
                    .insert(path.clone());
                if !album.trim().is_empty() && album != "Unknown Album" {
                    artist_unique_albums
                        .entry(artist.clone())
                        .or_default()
                        .insert(album.clone());
                }
                let entry = artist_top_track.entry(artist.clone()).or_insert((
                    title.clone(),
                    path.clone(),
                    0,
                ));
                if plays > entry.2 {
                    *entry = (title.clone(), path.clone(), plays);
                }
            }
            if !album.trim().is_empty() && album != "Unknown Album" {
                album_unique_tracks
                    .entry(album.clone())
                    .or_default()
                    .insert(path.clone());
                let entry = album_top_track.entry(album.clone()).or_insert((
                    artist.clone(),
                    title.clone(),
                    path.clone(),
                    0,
                ));
                if plays > entry.3 {
                    *entry = (artist.clone(), title.clone(), path.clone(), plays);
                }
            }

            for g in &track_genres {
                if !artist.trim().is_empty() && artist != "Unknown Artist" {
                    *genre_artist_plays
                        .entry(g.clone())
                        .or_default()
                        .entry(artist.clone())
                        .or_default() += plays;
                }
                let te = genre_track_plays
                    .entry(g.clone())
                    .or_insert_with(|| (title.clone(), 0));
                if plays > te.1 {
                    *te = (title.clone(), plays);
                }
            }

            if let Some(ry) = release_year {
                if (1900..=2100).contains(&ry) {
                    let decade = (ry / 10) * 10;
                    *decade_counts.entry(decade).or_default() += plays;
                    *release_year_counts.entry(ry).or_default() += plays;
                    year_weighted_sum += (ry as u64) * (plays as u64);
                    year_weight_total += plays as u64;
                    if oldest_track.as_ref().map(|o| ry < o.2).unwrap_or(true) {
                        oldest_track = Some((title.clone(), artist.clone(), ry));
                    }
                    if newest_track.as_ref().map(|n| ry > n.2).unwrap_or(true) {
                        newest_track = Some((title.clone(), artist.clone(), ry));
                    }
                }
            }

            top_tracks.push(WrappedTrack {
                path: path.clone(),
                title,
                artist,
                album,
                play_count: plays,
                estimated_minutes: duration_mins * plays as f64,
                year: release_year,
            });
        }
    }

    top_tracks.sort_by(|a, b| {
        b.play_count
            .cmp(&a.play_count)
            .then_with(|| {
                b.estimated_minutes
                    .partial_cmp(&a.estimated_minutes)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.title.cmp(&b.title))
    });
    let unique_tracks = top_tracks.len();
    top_tracks.truncate(100);

    // 4. Top Artists, Albums, Genres + Yearly Trophy Showcase
    let mut top_artists: Vec<WrappedArtist> = Vec::new();
    let mut top_albums: Vec<WrappedAlbum> = Vec::new();
    let mut top_genres: Vec<WrappedGenre> = Vec::new();
    let mut trophies_this_year: Vec<WrappedTrophy> = Vec::new();

    let mut unique_artists = 0usize;
    let mut unique_albums = 0usize;
    let mut unique_genres = 0usize;
    let mut top5_artists_pct = 0.0f32;
    let mut mid_artists_pct = 0.0f32;
    let mut deep_cuts_pct = 0.0f32;

    if let Some(yr) = yr_opt {
        unique_artists = yr.artist_minutes.len();
        unique_albums = yr.album_minutes.len();
        unique_genres = yr
            .genre_minutes
            .keys()
            .filter(|g| !g.trim().is_empty() && g.as_str() != "Unknown")
            .count();

        let denom_mins = total_minutes.max(1.0);

        let mut artists_raw: Vec<(String, f64, u32)> = yr
            .artist_minutes
            .iter()
            .filter(|(name, mins)| !name.trim().is_empty() && **mins > 0.0)
            .map(|(name, &mins)| {
                let plays = yr.artist_track_counts.get(name).copied().unwrap_or(0);
                (name.clone(), mins, plays)
            })
            .collect();
        artists_raw.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.2.cmp(&a.2))
        });

        let artist_sum: f64 = artists_raw.iter().map(|(_, m, _)| *m).sum::<f64>().max(1.0);
        let t5_m: f64 = artists_raw.iter().take(5).map(|(_, m, _)| *m).sum();
        let mid_m: f64 = artists_raw.iter().skip(5).take(10).map(|(_, m, _)| *m).sum();
        let deep_m: f64 = artists_raw.iter().skip(15).map(|(_, m, _)| *m).sum();
        top5_artists_pct = ((t5_m / artist_sum) * 100.0).clamp(0.0, 100.0) as f32;
        mid_artists_pct = ((mid_m / artist_sum) * 100.0).clamp(0.0, 100.0) as f32;
        deep_cuts_pct = ((deep_m / artist_sum) * 100.0).clamp(0.0, 100.0) as f32;

        for (name, _mins, plays) in &artists_raw {
            if let Some(tier) = highest_tier_for("Artist", *plays) {
                trophies_this_year.push(WrappedTrophy {
                    entity_type: "Artist".to_string(),
                    entity_name: name.clone(),
                    tier,
                    plays: *plays,
                });
            }
        }

        for (name, mins, plays) in artists_raw.into_iter().take(10) {
            let (top_track_title, top_track_path) = artist_top_track
                .get(&name)
                .map(|(t, p, _)| (Some(t.clone()), Some(p.clone())))
                .unwrap_or_else(|| (None, artist_sample_path.get(name.as_str()).cloned()));
            let highest_tier = highest_tier_for("Artist", plays);
            top_artists.push(WrappedArtist {
                name,
                minutes: mins,
                plays,
                share_pct: ((mins / denom_mins) * 100.0).clamp(0.0, 100.0) as f32,
                preview_track_title: top_track_title.clone(),
                preview_track_path: top_track_path.clone(),
                album_cover_paths: Vec::new(),
                top_track_title,
                top_track_path,
                highest_tier,
            });
        }

        let mut albums_raw: Vec<(String, f64, u32)> = yr
            .album_minutes
            .iter()
            .filter(|(name, mins)| {
                !name.trim().is_empty() && name.as_str() != "Unknown" && **mins > 0.0
            })
            .map(|(name, &mins)| {
                let plays = yr.album_track_counts.get(name).copied().unwrap_or(0);
                (name.clone(), mins, plays)
            })
            .collect();
        albums_raw.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.2.cmp(&a.2))
        });

        for (name, _mins, plays) in &albums_raw {
            if let Some(tier) = highest_tier_for("Album", *plays) {
                trophies_this_year.push(WrappedTrophy {
                    entity_type: "Album".to_string(),
                    entity_name: name.clone(),
                    tier,
                    plays: *plays,
                });
            }
        }

        for (name, mins, plays) in albums_raw.into_iter().take(10) {
            let (artist, sample_track_title, sample_track_path) = album_top_track
                .get(&name)
                .map(|(a, tt, p, _)| (a.clone(), Some(tt.clone()), Some(p.clone())))
                .or_else(|| {
                    album_meta
                        .get(name.as_str())
                        .map(|(a, p)| (a.clone(), None, Some(p.clone())))
                })
                .unwrap_or_else(|| (String::new(), None, None));
            let highest_tier = highest_tier_for("Album", plays);
            top_albums.push(WrappedAlbum {
                name,
                artist,
                minutes: mins,
                plays,
                preview_track_title: sample_track_title.clone(),
                preview_track_path: sample_track_path.clone(),
                sample_track_title,
                sample_track_path,
                highest_tier,
            });
        }

        let total_genre_mins: f64 = yr
            .genre_minutes
            .iter()
            .filter(|(g, _)| !g.trim().is_empty() && g.as_str() != "Unknown")
            .map(|(_, m)| *m)
            .sum::<f64>()
            .max(1.0);

        let mut genres_raw: Vec<(String, f64, u32)> = yr
            .genre_minutes
            .iter()
            .filter(|(name, mins)| {
                !name.trim().is_empty() && name.as_str() != "Unknown" && **mins > 0.0
            })
            .map(|(name, &mins)| {
                let plays = yr.genre_track_counts.get(name).copied().unwrap_or(0);
                (name.clone(), mins, plays)
            })
            .collect();
        genres_raw.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.2.cmp(&a.2))
        });

        for (name, _mins, plays) in &genres_raw {
            if let Some(tier) = highest_tier_for("Genre", *plays) {
                trophies_this_year.push(WrappedTrophy {
                    entity_type: "Genre".to_string(),
                    entity_name: name.clone(),
                    tier,
                    plays: *plays,
                });
            }
        }

        for (name, mins, plays) in genres_raw.into_iter().take(15) {
            let highest_tier = highest_tier_for("Genre", plays);
            top_genres.push(WrappedGenre {
                name,
                minutes: mins,
                plays,
                share_pct: ((mins / total_genre_mins) * 100.0).clamp(0.0, 100.0) as f32,
                highest_tier,
            });
        }
    }

    // 4a. Pick distinct preview tracks across Top 5 Songs -> Top 5 Albums -> Top 5 Artists
    // so when Top Song, Top Album, and Top Artist overlap, each countdown plays a fresh track!
    {
        use rand::seq::SliceRandom;
        let mut rng = rand::thread_rng();
        let mut used_paths: std::collections::HashSet<PathBuf> = top_tracks
            .iter()
            .take(5)
            .map(|t| t.path.clone())
            .collect();

        // Build per-album & per-artist candidate lists from all_tracks (preferring tracks played in `year`)
        let yr_plays = yr_opt.map(|y| &y.track_play_counts);

        for al in top_albums.iter_mut().take(5) {
            let mut played_candidates: Vec<(&str, PathBuf)> = Vec::new();
            let mut other_candidates: Vec<(&str, PathBuf)> = Vec::new();
            for t in all_tracks {
                if t.album.trim() == al.name && !used_paths.contains(&t.path) {
                    let was_played = yr_plays
                        .and_then(|m| m.get(&t.path))
                        .copied()
                        .unwrap_or(0)
                        > 0;
                    if was_played {
                        played_candidates.push((t.title.as_str(), t.path.clone()));
                    } else {
                        other_candidates.push((t.title.as_str(), t.path.clone()));
                    }
                }
            }
            let picked = if !played_candidates.is_empty() {
                played_candidates.choose(&mut rng).cloned()
            } else if !other_candidates.is_empty() {
                other_candidates.choose(&mut rng).cloned()
            } else {
                None
            };
            if let Some((title, path)) = picked {
                used_paths.insert(path.clone());
                al.preview_track_title = Some(title.to_string());
                al.preview_track_path = Some(path);
            } else if let Some(ref p) = al.sample_track_path {
                used_paths.insert(p.clone());
            }
        }

        for ar in top_artists.iter_mut().take(5) {
            let mut played_candidates: Vec<(&str, PathBuf)> = Vec::new();
            let mut other_candidates: Vec<(&str, PathBuf)> = Vec::new();
            for t in all_tracks {
                if t.artist == ar.name && !used_paths.contains(&t.path) {
                    let was_played = yr_plays
                        .and_then(|m| m.get(&t.path))
                        .copied()
                        .unwrap_or(0)
                        > 0;
                    if was_played {
                        played_candidates.push((t.title.as_str(), t.path.clone()));
                    } else {
                        other_candidates.push((t.title.as_str(), t.path.clone()));
                    }
                }
            }
            let picked = if !played_candidates.is_empty() {
                played_candidates.choose(&mut rng).cloned()
            } else if !other_candidates.is_empty() {
                other_candidates.choose(&mut rng).cloned()
            } else {
                None
            };
            if let Some((title, path)) = picked {
                used_paths.insert(path.clone());
                ar.preview_track_title = Some(title.to_string());
                ar.preview_track_path = Some(path);
            } else if let Some(ref p) = ar.top_track_path {
                used_paths.insert(p.clone());
            }

            // Collect up to 4 distinct albums by this artist for the artist collage
            let mut album_candidates: Vec<(f64, String, PathBuf)> = Vec::new();
            let mut seen_albums: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            for t in all_tracks {
                if t.artist == ar.name {
                    let alb_key = t.album.trim().to_string();
                    if alb_key.is_empty() || seen_albums.contains(&alb_key) {
                        continue;
                    }
                    seen_albums.insert(alb_key.clone());
                    let alb_mins = yr_opt
                        .and_then(|y| y.album_minutes.get(&alb_key))
                        .copied()
                        .unwrap_or(0.0);
                    album_candidates.push((alb_mins, alb_key, t.path.clone()));
                }
            }
            album_candidates.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.1.cmp(&b.1))
            });
            ar.album_cover_paths = album_candidates
                .into_iter()
                .take(4)
                .map(|(_, _, p)| p)
                .collect();
            if ar.album_cover_paths.is_empty() {
                if let Some(ref p) = ar.top_track_path {
                    ar.album_cover_paths.push(p.clone());
                }
            }
        }
    }

    // 4b. Genre Deep Dive & Sonic Vibe
    let genre_deep_dive = build_genre_deep_dive(
        yr_opt,
        &top_genres,
        &genre_artist_plays,
        &genre_track_plays,
        crossover_tracks_count,
    );

    // 4c. Deep Cuts, Loyalty & Listening Habits
    let library_total_tracks = all_tracks.len();
    let library_coverage_pct = if library_total_tracks > 0 {
        ((unique_tracks as f32 / library_total_tracks as f32) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let avg_track_length_secs = if weighted_duration_plays > 0 {
        (weighted_duration_secs / weighted_duration_plays as f64).round() as u32
    } else {
        215
    };
    let avg_plays_per_unique = if unique_tracks > 0 {
        (total_plays as f32 / unique_tracks as f32).max(1.0)
    } else {
        1.0
    };
    let obsession_multiplier = top_tracks
        .first()
        .map(|t| (t.play_count as f32 / avg_plays_per_unique).max(1.0))
        .unwrap_or(1.0);

    let (top_artist_unique_tracks, top_artist_unique_albums) = top_artists
        .first()
        .map(|a| {
            (
                artist_unique_tracks
                    .get(&a.name)
                    .map(|s| s.len())
                    .unwrap_or(0),
                artist_unique_albums
                    .get(&a.name)
                    .map(|s| s.len())
                    .unwrap_or(0),
            )
        })
        .unwrap_or((0, 0));

    let top5_album_track_counts: Vec<usize> = top_albums
        .iter()
        .take(5)
        .filter_map(|al| album_unique_tracks.get(&al.name).map(|s| s.len()))
        .collect();
    let album_commitment_avg = if !top5_album_track_counts.is_empty() {
        top5_album_track_counts.iter().sum::<usize>() as f32 / top5_album_track_counts.len() as f32
    } else {
        0.0
    };

    let wd_total: f64 = weekday_minutes.iter().sum();
    let weekend_mins = weekday_minutes[5] + weekday_minutes[6];
    let weekend_share_pct = if wd_total > 0.0 {
        ((weekend_mins / wd_total) * 100.0) as f32
    } else {
        28.6
    };

    let habits = ListeningHabits {
        library_total_tracks,
        library_coverage_pct,
        one_hit_wonders,
        avg_track_length_secs,
        obsession_multiplier,
        top_artist_unique_tracks,
        top_artist_unique_albums,
        album_commitment_avg,
        weekend_share_pct,
        top5_artists_pct,
        mid_artists_pct,
        deep_cuts_pct,
    };

    trophies_this_year.sort_by(|a, b| {
        let sa = crate::stats::get_achievement_score("Yearly", &a.tier);
        let sb = crate::stats::get_achievement_score("Yearly", &b.tier);
        sb.cmp(&sa)
            .then_with(|| b.plays.cmp(&a.plays))
            .then_with(|| a.entity_name.cmp(&b.entity_name))
    });
    let total_trophies_this_year = trophies_this_year.len();
    trophies_this_year.truncate(12);

    // 5. Extras (24h clock, seasons, first/last track — populated automatically in 2027+)
    let mut hourly_minutes = Vec::new();
    let mut seasonal_top = Vec::new();
    let mut first_track = None;
    let mut last_track = None;

    if let Some(extras) = db.yearly_extras.get(&year) {
        if extras.hourly_minutes.len() == 24
            && extras.hourly_minutes.iter().any(|&v| v > 0.0)
        {
            hourly_minutes = extras.hourly_minutes.clone();
        }

        let seasons: [(&str, [u32; 3]); 4] = [
            ("Q1 (Jan–Mar)", [1, 2, 3]),
            ("Q2 (Apr–Jun)", [4, 5, 6]),
            ("Q3 (Jul–Sep)", [7, 8, 9]),
            ("Q4 (Oct–Dec)", [10, 11, 12]),
        ];
        for (label, months) in seasons {
            let mut s_artists: HashMap<String, f64> = HashMap::new();
            let mut s_genres: HashMap<String, f64> = HashMap::new();
            let mut s_mins = 0.0;
            for m in months {
                s_mins += monthly_minutes[(m - 1) as usize];
                if let Some(am) = extras.monthly_artist_minutes.get(&m) {
                    for (a, v) in am {
                        *s_artists.entry(a.clone()).or_default() += v;
                    }
                }
                if let Some(gm) = extras.monthly_genre_minutes.get(&m) {
                    for (g, v) in gm {
                        if g != "Unknown" {
                            *s_genres.entry(g.clone()).or_default() += v;
                        }
                    }
                }
            }
            if let Some((top_artist, _)) = s_artists
                .into_iter()
                .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            {
                let top_genre = s_genres
                    .into_iter()
                    .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(g, _)| g)
                    .unwrap_or_else(|| "-".to_string());
                let sample_track_path = artist_top_track
                    .get(&top_artist)
                    .map(|(_, p, _)| p.clone())
                    .or_else(|| artist_sample_path.get(top_artist.as_str()).cloned());
                seasonal_top.push(SeasonSummary {
                    season_name: label.to_string(),
                    top_artist,
                    top_genre,
                    minutes: s_mins,
                    sample_track_path,
                });
            }
        }

        if let Some((ref path, _)) = extras.first_track {
            first_track = Some(resolve_wrapped_track(path, 1, &track_by_path));
        }
        if let Some((ref path, _)) = extras.last_track {
            last_track = Some(resolve_wrapped_track(path, 1, &track_by_path));
        }
    }

    // 6. Decade breakdown & Musical Age (Reminiscence Bump)
    let decade_breakdown: Vec<(u32, u32)> = decade_counts.into_iter().collect();
    let avg_release_year = if year_weight_total > 0 {
        Some((year_weighted_sum / year_weight_total) as u32)
    } else {
        None
    };
    let musical_age = compute_musical_age(
        year,
        &release_year_counts,
        avg_release_year,
        oldest_track.as_ref().map(|o| o.2),
        newest_track.as_ref().map(|n| n.2),
    );

    // 7. Year-over-Year delta (when year - 1 exists)
    let prev_year = year.saturating_sub(1);
    let yoy_delta = if prev_year > 0 {
        let prev_summary = db.wrapped_snapshots.get(&prev_year).map(|s| {
            (
                s.total_minutes,
                s.total_plays,
                s.top_artists.first().map(|a| a.name.clone()),
            )
        }).or_else(|| {
            db.yearly_buckets.get(&prev_year).map(|y| {
                let top_a = y
                    .artist_minutes
                    .iter()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(k, _)| k.clone());
                (y.total_minutes, y.track_play_count, top_a)
            })
        });

        prev_summary.and_then(|(pm, pp, pa)| {
            if pm < MIN_WRAPPED_MINUTES && pp < MIN_WRAPPED_PLAYS {
                return None;
            }
            let minutes_delta_pct = if pm > 0.0 {
                ((total_minutes - pm) / pm) * 100.0
            } else {
                0.0
            };
            let plays_delta_pct = if pp > 0 {
                ((total_plays as f64 - pp as f64) / pp as f64) * 100.0
            } else {
                0.0
            };
            let cur_top_a = top_artists.first().map(|a| a.name.as_str());
            let new_top_artist = match (&pa, cur_top_a) {
                (Some(old), Some(cur)) => old.as_str() != cur,
                _ => false,
            };
            Some(YearOverYearDelta {
                prev_year,
                minutes_delta_pct,
                plays_delta_pct,
                prev_top_artist: pa,
                new_top_artist,
            })
        })
    } else {
        None
    };

    // 8. Listener Archetype
    let archetype = compute_archetype(
        year,
        total_minutes,
        total_plays,
        unique_tracks,
        unique_artists,
        unique_genres,
        longest_session_minutes,
        longest_streak_days,
        top_artists.first().map(|a| a.share_pct).unwrap_or(0.0),
        top_tracks.first().map(|t| t.play_count).unwrap_or(0),
        avg_release_year,
    );

    Some(WrappedSnapshot {
        snapshot_version: WRAPPED_SNAPSHOT_VERSION,
        year,
        total_minutes,
        total_plays,
        unique_tracks,
        unique_artists,
        unique_albums,
        unique_genres,
        active_days,
        days_in_year: if is_leap_year(year) { 366 } else { 365 },
        longest_streak_days,
        longest_session_minutes,
        longest_session_date,
        biggest_day_minutes,
        biggest_day_plays,
        biggest_day_date,
        monthly_minutes,
        weekday_minutes,
        daily_minutes,
        hourly_minutes,
        seasonal_top,
        top_tracks,
        top_artists,
        top_albums,
        top_genres,
        decade_breakdown,
        avg_release_year,
        oldest_track,
        newest_track,
        trophies_this_year,
        total_trophies_this_year,
        archetype,
        yoy_delta,
        first_track,
        last_track,
        genre_deep_dive,
        habits,
        musical_age,
    })
}

fn compute_musical_age(
    wrapped_year: u32,
    release_year_counts: &BTreeMap<u32, u32>,
    avg_release_year: Option<u32>,
    oldest_year: Option<u32>,
    newest_year: Option<u32>,
) -> Option<MusicalAgeProfile> {
    if release_year_counts.is_empty() {
        return None;
    }

    // Find the dominant 5-year music window (just like Spotify's Listening Age reminiscence bump)
    let min_yr = *release_year_counts.keys().next()?;
    let max_yr = *release_year_counts.keys().next_back()?;
    let mut best_start = avg_release_year.unwrap_or(max_yr).saturating_sub(2);
    let mut best_sum: u32 = 0;

    for start in min_yr..=max_yr {
        let end = start + 4;
        let sum: u32 = release_year_counts
            .range(start..=end)
            .map(|(_, &c)| c)
            .sum();
        if sum > best_sum {
            best_sum = sum;
            best_start = start;
        }
    }

    let window_end = (best_start + 4).min(wrapped_year);
    // Weighted center within that dominant 5-year window
    let mut win_wsum: u64 = 0;
    let mut win_wtot: u64 = 0;
    for (&y, &c) in release_year_counts.range(best_start..=window_end) {
        win_wsum += y as u64 * c as u64;
        win_wtot += c as u64;
    }
    let dominant_era_year = if win_wtot > 0 {
        (win_wsum / win_wtot) as u32
    } else {
        avg_release_year.unwrap_or(best_start + 2)
    };

    // Reminiscence bump midpoint ~ age 19 during formative years
    let musical_age = (wrapped_year.saturating_sub(dominant_era_year) + 19).clamp(16, 85);

    let (era_persona, era_blurb) = match dominant_era_year {
        0..=1969 => (
            "60s Vinyl Revolutionist",
            format!(
                "Your ears live in the golden late-60s ({best_start}–{window_end}) — the formative era of a {musical_age}-year-old audiophile."
            ),
        ),
        1970..=1979 => (
            "70s Analog Hi-Fi Purist",
            format!(
                "Warm tape saturation and {best_start}–{window_end} classics pulled you in — giving your listening soul an age of {musical_age}."
            ),
        ),
        1980..=1989 => (
            "80s Neon Cassette Dreamer",
            format!(
                "Your sweet spot landed squarely in {best_start}–{window_end} — peak Walkman years, tuning your musical age to {musical_age}."
            ),
        ),
        1990..=1999 => (
            "90s CD-Binder Kid",
            format!(
                "You gravitated hardest to {best_start}–{window_end} — the exact formative years of someone aged {musical_age} today."
            ),
        ),
        2000..=2009 => (
            "2000s iPod Classic Generation",
            format!(
                "Your heavy rotation centered on {best_start}–{window_end} — click-wheel nostalgia putting your musical age at {musical_age}."
            ),
        ),
        2010..=2019 => (
            "2010s Festival Headliner",
            format!(
                "Your library peaked in {best_start}–{window_end} — modern classics that place your listening age right at {musical_age}."
            ),
        ),
        _ => (
            "2020s Bleeding-Edge Tastemaker",
            format!(
                "Fresh releases from {best_start}–{window_end} dominated your speakers — giving you a youthful musical age of {musical_age}."
            ),
        ),
    };

    let history_span_years = match (oldest_year, newest_year) {
        (Some(o), Some(n)) if n >= o => n - o,
        _ => max_yr.saturating_sub(min_yr),
    };

    Some(MusicalAgeProfile {
        musical_age,
        dominant_era_year,
        window_start_year: best_start,
        window_end_year: window_end,
        era_persona: era_persona.to_string(),
        era_blurb,
        history_span_years,
        release_year_plays: release_year_counts.iter().map(|(&y, &c)| (y, c)).collect(),
    })
}

fn build_genre_deep_dive(
    yr_opt: Option<&crate::stats::YearlyStats>,
    top_genres: &[WrappedGenre],
    genre_artist_plays: &HashMap<String, HashMap<String, u32>>,
    genre_track_plays: &HashMap<String, (String, u32)>,
    crossover_tracks_count: usize,
) -> GenreDeepDive {
    let top_genre_name = top_genres
        .first()
        .map(|g| g.name.clone())
        .unwrap_or_else(|| "Music".to_string());

    let top_genre_top_artist = genre_artist_plays
        .get(&top_genre_name)
        .and_then(|m| m.iter().max_by_key(|(_, c)| **c).map(|(a, _)| a.clone()));

    let top_genre_top_track = genre_track_plays
        .get(&top_genre_name)
        .map(|(t, _)| t.clone());

    let sub_genres: Vec<String> = top_genres
        .iter()
        .skip(5)
        .take(7)
        .map(|g| g.name.clone())
        .collect();

    // Find an intriguing niche genre (prefer 2..=15 plays, else lowest positive genre outside top 5)
    let niche_genre = yr_opt.and_then(|yr| {
        let mut candidates: Vec<(String, u32)> = yr
            .genre_track_counts
            .iter()
            .filter(|(g, &c)| {
                !g.trim().is_empty()
                    && g.as_str() != "Unknown"
                    && c >= 1
                    && !top_genres.iter().take(5).any(|tg| &tg.name == *g)
            })
            .map(|(g, &c)| (g.clone(), c))
            .collect();
        candidates.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        candidates
            .iter()
            .find(|(_, c)| (2..=15).contains(c))
            .or_else(|| candidates.first())
            .cloned()
    });

    // Normalized Shannon entropy across all genres -> 0..=100 Diversity Score
    let diversity_score = if let Some(yr) = yr_opt {
        let vals: Vec<f64> = yr
            .genre_minutes
            .iter()
            .filter(|(g, &m)| !g.trim().is_empty() && g.as_str() != "Unknown" && m > 0.0)
            .map(|(_, &m)| m)
            .collect();
        let total: f64 = vals.iter().sum();
        if vals.len() <= 1 || total <= 0.0 {
            15
        } else {
            let entropy: f64 = vals
                .iter()
                .map(|&v| {
                    let p = v / total;
                    -p * p.ln()
                })
                .sum();
            let max_e = (vals.len() as f64).ln().max(1.0);
            let breadth_bonus = (vals.len() as f64 / 30.0).clamp(0.0, 1.0) * 18.0;
            (((entropy / max_e) * 82.0 + breadth_bonus).round() as u32).clamp(10, 99)
        }
    } else {
        50
    };

    let diversity_label = match diversity_score {
        80..=100 => "Hyper-Eclectic Explorer",
        65..=79 => "Wide-Spectrum Wanderer",
        45..=64 => "Balanced Tastemaker",
        _ => "Laser-Focused Purist",
    }
    .to_string();

    // Derive a vivid sonic vibe readout from top 3 genres
    let joined = top_genres
        .iter()
        .take(3)
        .map(|g| g.name.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");

    let (sonic_vibe_title, sonic_vibe_desc) = if joined.contains("metal")
        || joined.contains("punk")
        || joined.contains("grunge")
        || joined.contains("hardcore")
        || joined.contains("rock")
    {
        (
            "High-Voltage Grit & Guitars",
            "Amplified energy, raw riffs, and kinetic momentum anchored your sonic palette this year.",
        )
    } else if joined.contains("electronic")
        || joined.contains("synth")
        || joined.contains("techno")
        || joined.contains("house")
        || joined.contains("ambient")
        || joined.contains("dnb")
    {
        (
            "Neon Pulse & Late-Night Circuits",
            "Textured synths, hypnotic low-end, and atmospheric sound design powered your sessions.",
        )
    } else if joined.contains("jazz")
        || joined.contains("soul")
        || joined.contains("funk")
        || joined.contains("blues")
    {
        (
            "Velvet Grooves & Brass Warmth",
            "Rich improvisation, pocket rhythms, and timeless musicianship defined your listening.",
        )
    } else if joined.contains("hip")
        || joined.contains("rap")
        || joined.contains("r&b")
        || joined.contains("trap")
    {
        (
            "Heavy Beats & Lyric Craft",
            "Crisp drums, razor-sharp flows, and effortless groove kept your speakers moving.",
        )
    } else if joined.contains("classical")
        || joined.contains("soundtrack")
        || joined.contains("acoustic")
        || joined.contains("folk")
    {
        (
            "Cinematic Craft & Organic Acoustics",
            "Sweeping dynamics, intimate instrumentation, and storytelling led your year in audio.",
        )
    } else if joined.contains("indie")
        || joined.contains("alternative")
        || joined.contains("pop")
        || joined.contains("shoegaze")
    {
        (
            "Technicolor Hooks & Indie Reverie",
            "Left-of-center melodies, warm textures, and infectious choruses colored your rotation.",
        )
    } else {
        (
            "Genre-Bending Sonic Fusion",
            "An unmistakable personal mix that refuses to sit neatly in a single box.",
        )
    };

    GenreDeepDive {
        top_genre_name,
        top_genre_top_artist,
        top_genre_top_track,
        niche_genre,
        sub_genres,
        crossover_tracks_count,
        diversity_score,
        diversity_label,
        sonic_vibe_title: sonic_vibe_title.to_string(),
        sonic_vibe_desc: sonic_vibe_desc.to_string(),
    }
}

fn resolve_wrapped_track(
    path: &Path,
    plays: u32,
    track_by_path: &HashMap<&Path, &Track>,
) -> WrappedTrack {
    if let Some(t) = track_by_path.get(path) {
        WrappedTrack {
            path: path.to_path_buf(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            play_count: plays,
            estimated_minutes: (t.duration.as_secs_f64() / 60.0) * plays as f64,
            year: t.year,
        }
    } else {
        WrappedTrack {
            path: path.to_path_buf(),
            title: fallback_title_from_path(path),
            artist: "Unknown Artist".to_string(),
            album: fallback_album_from_path(path),
            play_count: plays,
            estimated_minutes: 3.5 * plays as f64,
            year: None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_archetype(
    year: u32,
    total_minutes: f64,
    total_plays: u32,
    unique_tracks: usize,
    unique_artists: usize,
    unique_genres: usize,
    longest_session_minutes: f64,
    longest_streak_days: u32,
    top_artist_share_pct: f32,
    top_track_plays: u32,
    avg_release_year: Option<u32>,
) -> ListenerArchetype {
    let repeat_ratio = if unique_tracks > 0 {
        total_plays as f64 / unique_tracks as f64
    } else {
        1.0
    };
    let catalog_age = avg_release_year
        .map(|avg| year.saturating_sub(avg))
        .unwrap_or(0);

    let (kind_id, title, subtitle, tagline) = if longest_session_minutes >= 240.0 {
        (
            "marathoner",
            "The Marathoner",
            "Deep-Focus Endurance Listener",
            "When you press play, you lock in for the long haul — entire afternoons dissolve into one unbroken soundtrack.",
        )
    } else if unique_genres >= 45 && top_artist_share_pct < 18.0 {
        (
            "nomad",
            "The Genre Nomad",
            "Borderless Sound Explorer",
            "No single corner of your library can hold you for long — you weave freely across dozens of genres and moods.",
        )
    } else if top_artist_share_pct >= 25.0 {
        (
            "loyalist",
            "The Devotee",
            "Unshakable Artist Loyalist",
            "When an artist clicks with you, you go all in — deep cuts, B-sides, and full discographies on heavy rotation.",
        )
    } else if top_track_plays >= 40 || repeat_ratio >= 5.0 {
        (
            "repeater",
            "The Loop Alchemist",
            "Hook-Driven Obsessive",
            "Why move on when perfection is one click away? You know how to wring every ounce of magic from a favorite track.",
        )
    } else if catalog_age >= 18 {
        (
            "timetraveler",
            "The Time Traveler",
            "Keeper of Classic Eras",
            "Your ears gravitate toward timeless craft — spinning records that have already stood the test of decades.",
        )
    } else if longest_streak_days >= 21 {
        (
            "streak",
            "The Ritualist",
            "Daily Soundtrack Keeper",
            "Music isn't an occasional mood for you — it's a daily ritual that anchors every single week.",
        )
    } else if unique_artists >= 80 {
        (
            "curator",
            "The Curator",
            "Wide-Angle Library Architect",
            "You treat your offline collection like a living archive, rotating through a remarkably wide roster of artists.",
        )
    } else {
        (
            "audiophile",
            "The Local Audiophile",
            "Pure Offline Connoisseur",
            "Zero algorithms, zero clouds — just your curated library, played on your own terms all year long.",
        )
    };

    let mut traits = Vec::new();
    if longest_session_minutes >= 120.0 {
        let hrs = (longest_session_minutes / 60.0).floor() as u32;
        let rem = (longest_session_minutes % 60.0).round() as u32;
        traits.push(format!("{hrs}h {rem}m peak session"));
    }
    if unique_genres >= 20 {
        traits.push(format!("{unique_genres} genres explored"));
    }
    if longest_streak_days >= 7 {
        traits.push(format!("{longest_streak_days}-day streak"));
    }
    if total_minutes >= 6000.0 {
        traits.push(format!("{:.0} hours spun", total_minutes / 60.0));
    }
    if traits.len() < 3 {
        traits.push(format!("{unique_artists} artists in rotation"));
    }
    if traits.len() < 3 {
        traits.push(format!("{unique_tracks} unique songs"));
    }
    traits.truncate(3);

    ListenerArchetype {
        kind_id: kind_id.to_string(),
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        tagline: tagline.to_string(),
        traits,
    }
}

/// Loads a frozen `WrappedSnapshot` if already persisted for `year`, otherwise
/// builds it from `StatsDb` + `all_tracks` and freezes it into `stats.json`
/// once `year` is a completed calendar year.
pub fn load_or_build_wrapped(year: u32, all_tracks: &[Track]) -> Option<WrappedSnapshot> {
    let today = effective_today();
    let existing = crate::stats::get(|db| db.wrapped_snapshots.get(&year).cloned());
    if let Some(snap) = existing {
        // Return frozen snapshot once it matches the current schema version
        if snap.snapshot_version >= WRAPPED_SNAPSHOT_VERSION
            && (!snap.top_tracks.is_empty() || !snap.top_artists.is_empty())
        {
            return Some(snap);
        }
    }

    let built = crate::stats::get(|db| build_snapshot_from_db(db, year, all_tracks))?;

    if year < today.year() as u32 {
        let to_store = built.clone();
        crate::stats::write(|db| {
            db.wrapped_snapshots.insert(year, to_store);
        });
        crate::stats::flush();
    }

    Some(built)
}

/// Creates (or updates) a real omaTUNES playlist `"Wrapped <YEAR> — Top 100"`
/// in `db.json` and flushes immediately.
pub fn create_wrapped_playlist(snapshot: &WrappedSnapshot, all_tracks: &[Track]) -> (String, usize) {
    let name = format!("Wrapped {} — Top 100", snapshot.year);
    let known: std::collections::HashSet<&Path> =
        all_tracks.iter().map(|t| t.path.as_path()).collect();

    let paths: Vec<PathBuf> = snapshot
        .top_tracks
        .iter()
        .take(100)
        .filter(|wt| known.contains(wt.path.as_path()) || wt.path.exists())
        .map(|wt| wt.path.clone())
        .collect();

    let count = paths.len();
    if count > 0 {
        let pl_name = name.clone();
        crate::db::write(|db| {
            if !db.playlist_order.contains(&pl_name) {
                db.playlist_order.push(pl_name.clone());
            }
            db.playlists.insert(pl_name, paths);
        });
        crate::db::flush();
    }
    (name, count)
}

// ── Formatting Helpers ───────────────────────────────────────────────────────

pub fn format_duration_hm(minutes: f64) -> String {
    let total_mins = minutes.round() as u64;
    let h = total_mins / 60;
    let m = total_mins % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

pub fn format_comma_u64(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn format_pretty_date(date_str: &str) -> String {
    if let Ok(d) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
        d.format("%b %-d, %Y").to_string()
    } else {
        date_str.to_string()
    }
}

pub fn fun_time_comparison(minutes: f64) -> String {
    let hours = minutes / 60.0;
    if hours >= 400.0 {
        let flights = (hours / 14.0).round() as u32;
        format!("That's enough audio to fly non-stop across the Pacific {flights} times.")
    } else if hours >= 150.0 {
        let albums = (minutes / 45.0).round() as u32;
        format!("Roughly {albums} full studio albums played cover-to-cover.")
    } else if hours >= 40.0 {
        let marathons = (hours / 4.0).round() as u32;
        format!("Enough soundtrack to carry you through {marathons} full marathons.")
    } else {
        let vinyls = (minutes / 42.0).max(1.0).round() as u32;
        format!("Equivalent to spinning {vinyls} classic vinyl records end-to-end.")
    }
}

// ── Poster SVG / PNG Export (Zero New Crate Dependencies) ────────────────────

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut iter = s.chars();
    let collected: String = iter.by_ref().take(max).collect();
    if iter.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn color_hex(c: iced::Color) -> String {
    crate::ui::theme::color_to_hex(c)
}

/// Generates a crisp 1080×1350 theme-native SVG keepsake poster for `snapshot`.
pub fn render_poster_svg(
    snapshot: &WrappedSnapshot,
    palette: Palette,
    cover_bytes: Option<&[u8]>,
) -> String {
    let bg = color_hex(palette.base);
    let mantle = color_hex(palette.mantle);
    let surface0 = color_hex(palette.surface0);
    let text_c = color_hex(palette.text);
    let subtext = color_hex(palette.subtext);
    let accent = color_hex(palette.accent);
    let blue = color_hex(palette.blue);
    let green = color_hex(palette.green);
    let yellow = color_hex(palette.yellow);

    let total_mins_str = format_comma_u64(snapshot.total_minutes.round() as u64);
    let total_hrs_str = format!("{:.0}", snapshot.total_minutes / 60.0);
    let plays_str = format_comma_u64(snapshot.total_plays as u64);
    let top_genre = snapshot
        .top_genres
        .first()
        .map(|g| g.name.as_str())
        .unwrap_or("Music");

    let mut artists_svg = String::new();
    for (i, a) in snapshot.top_artists.iter().take(5).enumerate() {
        let y = 665 + i * 52;
        let name = xml_escape(&truncate_chars(&a.name, 22));
        let hrs = format_duration_hm(a.minutes);
        let rank_color = match i {
            0 => "#facc47",
            1 => "#c0c4cc",
            2 => "#d48a47",
            _ => subtext.as_str(),
        };
        artists_svg.push_str(&format!(
            r#"<text x="90" y="{y}" font-size="24" font-weight="700" fill="{rank_color}">#{}</text>
               <text x="140" y="{y}" font-size="24" font-weight="600" fill="{text_c}">{name}</text>
               <text x="500" y="{y}" font-size="19" text-anchor="end" fill="{subtext}">{hrs}</text>"#,
            i + 1
        ));
    }

    let mut tracks_svg = String::new();
    for (i, t) in snapshot.top_tracks.iter().take(5).enumerate() {
        let y = 665 + i * 52;
        let title = xml_escape(&truncate_chars(&t.title, 20));
        let plays = format!("{}×", t.play_count);
        let rank_color = match i {
            0 => "#facc47",
            1 => "#c0c4cc",
            2 => "#d48a47",
            _ => subtext.as_str(),
        };
        tracks_svg.push_str(&format!(
            r#"<text x="580" y="{y}" font-size="24" font-weight="700" fill="{rank_color}">#{}</text>
               <text x="630" y="{y}" font-size="24" font-weight="600" fill="{text_c}">{title}</text>
               <text x="990" y="{y}" font-size="19" text-anchor="end" fill="{subtext}">{plays}</text>"#,
            i + 1
        ));
    }

    let cover_block = if let Some(bytes) = cover_bytes {
        let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png"
        } else {
            "image/jpeg"
        };
        let b64 = base64_encode(bytes);
        format!(
            r#"<defs><clipPath id="coverClip"><rect x="740" y="130" width="260" height="260" rx="14"/></clipPath></defs>
               <rect x="736" y="126" width="268" height="268" rx="16" fill="{surface0}" stroke="{accent}" stroke-width="2"/>
               <image x="740" y="130" width="260" height="260" preserveAspectRatio="xMidYMid slice" clip-path="url(#coverClip)" href="data:{mime};base64,{b64}"/>"#
        )
    } else {
        format!(
            r#"<rect x="740" y="130" width="260" height="260" rx="14" fill="{surface0}" stroke="{accent}" stroke-width="2"/>
               <text x="870" y="280" font-size="78" text-anchor="middle" fill="{accent}">♪</text>"#
        )
    };

    let arch_title = xml_escape(&snapshot.archetype.title);
    let arch_sub = xml_escape(&snapshot.archetype.subtitle);
    let top_genre_xml = xml_escape(&truncate_chars(top_genre, 20));
    let top_track_caption = snapshot
        .top_tracks
        .first()
        .map(|t| xml_escape(&truncate_chars(&format!("{} — {}", t.title, t.artist), 36)))
        .unwrap_or_default();

    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350">
  <defs>
    <linearGradient id="bgGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="{bg}"/>
      <stop offset="100%" stop-color="{mantle}"/>
    </linearGradient>
    <radialGradient id="glow1" cx="15%" cy="12%" r="55%">
      <stop offset="0%" stop-color="{accent}" stop-opacity="0.24"/>
      <stop offset="100%" stop-color="{accent}" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="glow2" cx="88%" cy="82%" r="50%">
      <stop offset="0%" stop-color="{blue}" stop-opacity="0.18"/>
      <stop offset="100%" stop-color="{blue}" stop-opacity="0"/>
    </radialGradient>
  </defs>

  <rect width="1080" height="1350" fill="url(#bgGrad)"/>
  <rect width="1080" height="1350" fill="url(#glow1)"/>
  <rect width="1080" height="1350" fill="url(#glow2)"/>

  <rect x="44" y="44" width="992" height="1262" rx="18" fill="none" stroke="{surface0}" stroke-width="2"/>

  <!-- Header -->
  <text x="86" y="132" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="22" font-weight="700" letter-spacing="4" fill="{accent}">OMATUNES WRAPPED</text>
  <text x="84" y="252" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="118" font-weight="800" fill="{text_c}">{year}</text>
  <text x="88" y="302" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="22" fill="{subtext}">{arch_title} · {arch_sub}</text>
  <text x="88" y="346" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="18" fill="{green}">#1 Track: {top_track_caption}</text>

  {cover_block}

  <!-- Big Stat Strip -->
  <rect x="84" y="424" width="290" height="136" rx="12" fill="{mantle}" stroke="{surface0}" stroke-width="1.5"/>
  <text x="108" y="464" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="16" font-weight="700" fill="{subtext}">MINUTES LISTENED</text>
  <text x="108" y="520" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="44" font-weight="800" fill="{accent}">{total_mins_str}</text>
  <text x="108" y="546" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="15" fill="{subtext}">{total_hrs_str} hours total</text>

  <rect x="395" y="424" width="290" height="136" rx="12" fill="{mantle}" stroke="{surface0}" stroke-width="1.5"/>
  <text x="419" y="464" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="16" font-weight="700" fill="{subtext}">TRACKS PLAYED</text>
  <text x="419" y="520" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="44" font-weight="800" fill="{blue}">{plays_str}</text>
  <text x="419" y="546" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="15" fill="{subtext}">{unique_tracks} unique songs</text>

  <rect x="706" y="424" width="290" height="136" rx="12" fill="{mantle}" stroke="{surface0}" stroke-width="1.5"/>
  <text x="730" y="464" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="16" font-weight="700" fill="{subtext}">TOP GENRE</text>
  <text x="730" y="518" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="30" font-weight="800" fill="{yellow}">{top_genre_xml}</text>
  <text x="730" y="546" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="15" fill="{subtext}">{unique_genres} genres explored</text>

  <!-- Top 5 Artists & Top 5 Tracks -->
  <rect x="84" y="586" width="444" height="364" rx="12" fill="{mantle}" stroke="{surface0}" stroke-width="1.5"/>
  <text x="106" y="624" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="17" font-weight="700" letter-spacing="2" fill="{accent}">TOP ARTISTS</text>
  <g font-family="JetBrainsMono Nerd Font Mono, monospace">{artists_svg}</g>

  <rect x="552" y="586" width="444" height="364" rx="12" fill="{mantle}" stroke="{surface0}" stroke-width="1.5"/>
  <text x="574" y="624" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="17" font-weight="700" letter-spacing="2" fill="{accent}">TOP TRACKS</text>
  <g font-family="JetBrainsMono Nerd Font Mono, monospace">{tracks_svg}</g>

  <!-- Rhythm Highlights -->
  <rect x="84" y="976" width="912" height="186" rx="12" fill="{mantle}" stroke="{surface0}" stroke-width="1.5"/>
  <text x="108" y="1016" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="17" font-weight="700" letter-spacing="2" fill="{accent}">YEAR HIGHLIGHTS</text>

  <text x="108" y="1076" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="34" font-weight="800" fill="{green}">{active_days} days</text>
  <text x="108" y="1108" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="16" fill="{subtext}">active in {year}</text>

  <text x="380" y="1076" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="34" font-weight="800" fill="{yellow}">{longest_streak} days</text>
  <text x="380" y="1108" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="16" fill="{subtext}">longest streak</text>

  <text x="680" y="1076" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="34" font-weight="800" fill="{blue}">{longest_sess}</text>
  <text x="680" y="1108" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="16" fill="{subtext}">longest marathon session</text>

  <!-- Footer -->
  <line x1="84" y1="1210" x2="996" y2="1210" stroke="{surface0}" stroke-width="1.5"/>
  <text x="86" y="1260" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="18" fill="{subtext}">100% offline · powered by your local library</text>
  <text x="994" y="1260" font-family="JetBrainsMono Nerd Font Mono, monospace" font-size="18" font-weight="700" text-anchor="end" fill="{accent}">omaTUNES</text>
</svg>
"##,
        year = snapshot.year,
        unique_tracks = snapshot.unique_tracks,
        unique_genres = snapshot.unique_genres,
        active_days = snapshot.active_days,
        longest_streak = snapshot.longest_streak_days,
        longest_sess = format_duration_hm(snapshot.longest_session_minutes),
    )
}

/// Converts an SVG string to crisp 1080×1350 PNG bytes using `rsvg-convert` if available.
pub fn render_svg_to_png_bytes(svg: &str) -> Option<Vec<u8>> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("rsvg-convert")
        .args(["-w", "1080", "-h", "1350", "-f", "png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(svg.as_bytes()).ok()?;
    }
    let output = child.wait_with_output().ok()?;
    if output.status.success() && !output.stdout.is_empty() {
        Some(output.stdout)
    } else {
        None
    }
}

/// Saves the poster to `path` (PNG if `.png` and `rsvg-convert` is available,
/// otherwise writes `.svg`). Returns the actual written path.
pub fn save_poster_file(svg: &str, requested_path: &Path) -> Result<PathBuf, String> {
    let wants_png = requested_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("png"))
        .unwrap_or(false);

    if wants_png {
        if let Some(png_bytes) = render_svg_to_png_bytes(svg) {
            std::fs::write(requested_path, png_bytes)
                .map_err(|e| format!("Failed to write PNG: {e}"))?;
            return Ok(requested_path.to_path_buf());
        }
        // Fallback to SVG if rsvg-convert is unavailable
        let svg_path = requested_path.with_extension("svg");
        std::fs::write(&svg_path, svg).map_err(|e| format!("Failed to write SVG: {e}"))?;
        return Ok(svg_path);
    }

    std::fs::write(requested_path, svg).map_err(|e| format!("Failed to write SVG: {e}"))?;
    Ok(requested_path.to_path_buf())
}

/// Copies a rendered PNG poster directly to the system clipboard (Wayland `wl-copy`
/// first so clipboard persists reliably on Hyprland, falling back to `arboard`).
pub fn copy_poster_to_clipboard(svg: &str) -> Result<(), String> {
    let png_bytes = render_svg_to_png_bytes(svg)
        .ok_or_else(|| "PNG rendering requires rsvg-convert (use Save Poster for SVG)".to_string())?;

    // Try wl-copy first on Wayland/Hyprland so clipboard data stays alive
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        if let Ok(mut child) = Command::new("wl-copy")
            .args(["--type", "image/png"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                if stdin.write_all(&png_bytes).is_ok() {
                    drop(stdin);
                    if let Ok(status) = child.wait() {
                        if status.success() {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }

    let dyn_img = image::load_from_memory(&png_bytes)
        .map_err(|e| format!("Failed to decode PNG for clipboard: {e}"))?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    cb.set_image(arboard::ImageData {
        width: w as usize,
        height: h as usize,
        bytes: std::borrow::Cow::Owned(rgba.into_raw()),
    })
    .map_err(|e| format!("Failed to copy image: {e}"))
}

// ── Unit Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{DayStats, StatsDb};

    fn make_2026_db() -> StatsDb {
        let mut db = StatsDb::default();
        let mut yr = DayStats {
            total_minutes: 600.0,
            track_play_count: 150,
            ..Default::default()
        };
        yr.artist_minutes.insert("Daft Punk".to_string(), 400.0);
        yr.artist_track_counts.insert("Daft Punk".to_string(), 100);
        yr.artist_minutes.insert("Radiohead".to_string(), 200.0);
        yr.artist_track_counts.insert("Radiohead".to_string(), 50);
        yr.album_minutes.insert("Discovery".to_string(), 400.0);
        yr.album_track_counts.insert("Discovery".to_string(), 100);
        yr.genre_minutes.insert("Electronic".to_string(), 400.0);
        yr.genre_track_counts.insert("Electronic".to_string(), 100);
        yr.genre_minutes.insert("Rock".to_string(), 200.0);
        yr.genre_track_counts.insert("Rock".to_string(), 50);
        yr.track_play_counts
            .insert(PathBuf::from("/music/dp/one_more_time.flac"), 60);
        yr.track_play_counts
            .insert(PathBuf::from("/music/rh/paranoid_android.flac"), 30);
        db.yearly_buckets.insert(2026, yr);

        for day_num in 1..=5 {
            let mut d = DayStats {
                total_minutes: 120.0,
                track_play_count: 30,
                longest_session_minutes: if day_num == 3 { 185.0 } else { 45.0 },
                ..Default::default()
            };
            if day_num == 4 {
                d.total_minutes = 240.0;
            }
            db.daily_buckets
                .insert(format!("2026-08-0{day_num}"), d);
        }
        db
    }

    #[test]
    fn wrapped_unlocks_strictly_on_new_years_day_and_hides_after_jan_14() {
        let db = make_2026_db();
        let cfg = Config::default();

        // Dec 31, 2026 — year is not finished yet!
        let dec31 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        assert!(available_completed_years(&db, dec31).is_empty());
        assert_eq!(active_january_banner_year(&db, dec31), None);
        assert_eq!(should_auto_present_wrapped(&db, &cfg, dec31), None);

        // Jan 1, 2027 — unlocked, banner active, auto-presents!
        let jan1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(available_completed_years(&db, jan1), vec![2026]);
        assert_eq!(active_january_banner_year(&db, jan1), Some(2026));
        assert_eq!(should_auto_present_wrapped(&db, &cfg, jan1), Some(2026));

        // Jan 14, 2027 — final day of conspicuous toolbar banner
        let jan14 = NaiveDate::from_ymd_opt(2027, 1, 14).unwrap();
        assert_eq!(active_january_banner_year(&db, jan14), Some(2026));

        // Jan 15, 2027 — banner hides, but 2026 remains permanently in Settings archive
        let jan15 = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        assert_eq!(active_january_banner_year(&db, jan15), None);
        assert_eq!(available_completed_years(&db, jan15), vec![2026]);
    }

    #[test]
    fn auto_present_respects_seen_year_and_setting_toggle() {
        let db = make_2026_db();
        let jan1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();

        let mut cfg = Config::default();
        assert_eq!(should_auto_present_wrapped(&db, &cfg, jan1), Some(2026));

        cfg.last_wrapped_auto_shown_year = Some(2026);
        assert_eq!(should_auto_present_wrapped(&db, &cfg, jan1), None);

        cfg.last_wrapped_auto_shown_year = None;
        cfg.show_wrapped_on_new_year = false;
        assert_eq!(should_auto_present_wrapped(&db, &cfg, jan1), None);
    }

    #[test]
    fn build_snapshot_derives_daily_streak_session_and_rankings() {
        let db = make_2026_db();
        let tracks = vec![
            Track {
                id: 1,
                path: PathBuf::from("/music/dp/one_more_time.flac"),
                title: "One More Time".into(),
                artist: "Daft Punk".into(),
                album_artist: None,
                album: "Discovery".into(),
                album_id: 1,
                track_number: Some(1),
                disc_number: Some(1),
                duration: std::time::Duration::from_secs(320),
                cover_data: None,
                genre: "Electronic".into(),
                year: Some(2001),
                play_count: 60,
                liked: true,
                date_played: None,
                lyrics: String::new(),
            },
            Track {
                id: 2,
                path: PathBuf::from("/music/rh/paranoid_android.flac"),
                title: "Paranoid Android".into(),
                artist: "Radiohead".into(),
                album_artist: None,
                album: "OK Computer".into(),
                album_id: 2,
                track_number: Some(2),
                disc_number: Some(1),
                duration: std::time::Duration::from_secs(387),
                cover_data: None,
                genre: "Rock".into(),
                year: Some(1997),
                play_count: 30,
                liked: false,
                date_played: None,
                lyrics: String::new(),
            },
        ];

        let snap = build_snapshot_from_db(&db, 2026, &tracks).expect("snapshot should build");
        assert_eq!(snap.year, 2026);
        assert_eq!(snap.active_days, 5);
        assert_eq!(snap.longest_streak_days, 5);
        assert_eq!(snap.longest_session_minutes, 185.0);
        assert_eq!(snap.longest_session_date.as_deref(), Some("2026-08-03"));
        assert_eq!(snap.biggest_day_date.as_deref(), Some("2026-08-04"));
        assert_eq!(snap.top_artists[0].name, "Daft Punk");
        assert_eq!(snap.top_tracks[0].title, "One More Time");
        assert_eq!(snap.top_genres[0].name, "Electronic");
        assert!(snap.decade_breakdown.contains(&(1990, 30)));
        assert!(snap.decade_breakdown.contains(&(2000, 60)));
        assert!(!snap.trophies_this_year.is_empty());

        // Musical Age (reminiscence bump) computed cleanly from release years
        let ma = snap.musical_age.as_ref().expect("musical age computed");
        assert!(ma.dominant_era_year >= 1997 && ma.dominant_era_year <= 2001);
        assert!(ma.musical_age >= 16 && ma.musical_age <= 85);

        // Hook start offset: 25% into track, clamped cleanly
        assert_eq!(
            wrapped_hook_start_offset(std::time::Duration::from_secs(30)),
            std::time::Duration::ZERO
        );
        assert_eq!(
            wrapped_hook_start_offset(std::time::Duration::from_secs(200)),
            std::time::Duration::from_secs(50)
        );
        assert_eq!(
            wrapped_hook_start_offset(std::time::Duration::from_secs(600)),
            std::time::Duration::from_secs(75)
        );

        // SVG poster renders cleanly with escaped XML and year label
        let svg = render_poster_svg(&snap, Palette::default_lavender(), None);
        assert!(svg.contains("OMATUNES WRAPPED"));
        assert!(svg.contains("Daft Punk"));
        assert!(svg.contains("One More Time"));
    }

    #[test]
    fn countdown_previews_avoid_repeating_top_song_and_rotation_split_sums_to_100() {
        let mut db = StatsDb::default();
        let mut yr = DayStats {
            total_minutes: 900.0,
            track_play_count: 200,
            ..Default::default()
        };
        yr.artist_minutes.insert("Daft Punk".into(), 500.0);
        yr.artist_track_counts.insert("Daft Punk".into(), 120);
        yr.album_minutes.insert("Discovery".into(), 500.0);
        yr.album_track_counts.insert("Discovery".into(), 120);
        yr.genre_minutes.insert("Electronic".into(), 900.0);
        yr.genre_track_counts.insert("Electronic".into(), 200);
        // Add 20 extra artists so Top 5 / Mid (#6-#15) / Deep Cuts (#16+) are all populated
        for i in 1..=20 {
            let name = format!("Artist {i}");
            yr.artist_minutes.insert(name.clone(), 20.0);
            yr.artist_track_counts.insert(name, 4);
        }

        let p1 = PathBuf::from("/music/dp/one_more_time.flac");
        let p2 = PathBuf::from("/music/dp/aerodynamic.flac");
        let p3 = PathBuf::from("/music/dp/digital_love.flac");
        yr.track_play_counts.insert(p1.clone(), 80);
        yr.track_play_counts.insert(p2.clone(), 10);
        yr.track_play_counts.insert(p3.clone(), 5);
        db.yearly_buckets.insert(2026, yr);

        let make_track = |id: i64, path: PathBuf, title: &str| Track {
            id,
            path,
            title: title.into(),
            artist: "Daft Punk".into(),
            album_artist: None,
            album: "Discovery".into(),
            album_id: 1,
            track_number: Some(id as u32),
            disc_number: Some(1),
            duration: std::time::Duration::from_secs(240),
            cover_data: None,
            genre: "Electronic".into(),
            year: Some(2001),
            play_count: 10,
            liked: false,
            date_played: None,
            lyrics: String::new(),
        };
        let tracks = vec![
            make_track(1, p1.clone(), "One More Time"),
            make_track(2, p2.clone(), "Aerodynamic"),
            make_track(3, p3.clone(), "Digital Love"),
            // Additional tracks for other artists so Top 5 songs has 5 distinct entries
            // while p2 & p3 remain unused for Discovery / Daft Punk previews!
            Track {
                id: 4,
                path: PathBuf::from("/music/a1/t1.flac"),
                title: "A1 Track".into(),
                artist: "Artist 1".into(),
                album_artist: None,
                album: "Album 1".into(),
                album_id: 2,
                track_number: Some(1),
                disc_number: Some(1),
                duration: std::time::Duration::from_secs(200),
                cover_data: None,
                genre: "Electronic".into(),
                year: Some(2005),
                play_count: 50,
                liked: false,
                date_played: None,
                lyrics: String::new(),
            },
            Track {
                id: 5,
                path: PathBuf::from("/music/a2/t1.flac"),
                title: "A2 Track".into(),
                artist: "Artist 2".into(),
                album_artist: None,
                album: "Album 2".into(),
                album_id: 3,
                track_number: Some(1),
                disc_number: Some(1),
                duration: std::time::Duration::from_secs(200),
                cover_data: None,
                genre: "Electronic".into(),
                year: Some(2006),
                play_count: 45,
                liked: false,
                date_played: None,
                lyrics: String::new(),
            },
            Track {
                id: 6,
                path: PathBuf::from("/music/a3/t1.flac"),
                title: "A3 Track".into(),
                artist: "Artist 3".into(),
                album_artist: None,
                album: "Album 3".into(),
                album_id: 4,
                track_number: Some(1),
                disc_number: Some(1),
                duration: std::time::Duration::from_secs(200),
                cover_data: None,
                genre: "Electronic".into(),
                year: Some(2007),
                play_count: 40,
                liked: false,
                date_played: None,
                lyrics: String::new(),
            },
            Track {
                id: 7,
                path: PathBuf::from("/music/a4/t1.flac"),
                title: "A4 Track".into(),
                artist: "Artist 4".into(),
                album_artist: None,
                album: "Album 4".into(),
                album_id: 5,
                track_number: Some(1),
                disc_number: Some(1),
                duration: std::time::Duration::from_secs(200),
                cover_data: None,
                genre: "Electronic".into(),
                year: Some(2008),
                play_count: 35,
                liked: false,
                date_played: None,
                lyrics: String::new(),
            },
        ];
        // Give the 4 extra artist tracks higher play counts than p2/p3 so Top 5 Songs is [p1, a1, a2, a3, a4]
        let yr_mut = db.yearly_buckets.get_mut(&2026).unwrap();
        yr_mut.track_play_counts.insert(PathBuf::from("/music/a1/t1.flac"), 50);
        yr_mut.track_play_counts.insert(PathBuf::from("/music/a2/t1.flac"), 45);
        yr_mut.track_play_counts.insert(PathBuf::from("/music/a3/t1.flac"), 40);
        yr_mut.track_play_counts.insert(PathBuf::from("/music/a4/t1.flac"), 35);

        let snap = build_snapshot_from_db(&db, 2026, &tracks).expect("snapshot builds");
        let top_song_path = &snap.top_tracks[0].path;
        let top_album_preview = snap.top_albums[0]
            .preview_track_path
            .as_ref()
            .expect("album preview chosen");
        let top_artist_preview = snap.top_artists[0]
            .preview_track_path
            .as_ref()
            .expect("artist preview chosen");

        assert_eq!(top_song_path, &p1);
        assert_ne!(
            top_album_preview, top_song_path,
            "Top album preview should not repeat #1 song when other album tracks exist"
        );
        assert_ne!(
            top_artist_preview, top_song_path,
            "Top artist preview should not repeat #1 song when other artist tracks exist"
        );
        assert_ne!(
            top_artist_preview, top_album_preview,
            "Top artist preview should differ from top album preview when another track exists"
        );

        let rot_sum = snap.habits.top5_artists_pct
            + snap.habits.mid_artists_pct
            + snap.habits.deep_cuts_pct;
        assert!(
            (rot_sum - 100.0).abs() < 0.2,
            "Rotation split should sum to ~100%, got {rot_sum}"
        );
        assert!(snap.habits.top5_artists_pct > 0.0);
        assert!(snap.habits.mid_artists_pct > 0.0);
        assert!(snap.habits.deep_cuts_pct > 0.0);
        assert!(!snap.top_artists[0].album_cover_paths.is_empty());
    }

    #[test]
    fn countdown_window_runs_dec_27_to_dec_31_and_auto_pops_only_once() {
        let db = make_2026_db();
        let mut cfg = Config::default();

        // Dec 26 — too early (6 days before Jan 1)
        let dec26 = NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();
        assert_eq!(active_countdown(&db, dec26), None);
        assert_eq!(should_auto_present_countdown(&db, &cfg, dec26), None);

        // Dec 27..=31 -> 5, 4, 3, 2, 1 days remaining
        for (day, expected_rem) in [(27, 5), (28, 4), (29, 3), (30, 2), (31, 1)] {
            let d = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
            assert_eq!(
                active_countdown(&db, d),
                Some(WrappedCountdown {
                    target_year: 2026,
                    days_remaining: expected_rem,
                })
            );
        }

        // First launch during Dec 27-31 auto-presents once
        let dec27 = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        assert_eq!(
            should_auto_present_countdown(&db, &cfg, dec27),
            Some(WrappedCountdown {
                target_year: 2026,
                days_remaining: 5,
            })
        );
        // After being marked shown, subsequent days do NOT auto-pop (corner button only!)
        cfg.last_wrapped_countdown_shown_year = Some(2026);
        let dec28 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        assert_eq!(should_auto_present_countdown(&db, &cfg, dec28), None);
        assert!(active_countdown(&db, dec28).is_some());

        // Jan 1 — countdown ends and Wrapped unlocks!
        let jan1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(active_countdown(&db, jan1), None);
        assert_eq!(active_january_banner_year(&db, jan1), Some(2026));
    }

    #[test]
    fn countdown_gift_pulses_until_todays_teaser_is_opened() {
        let db = make_2026_db();
        let mut cfg = Config::default();
        let dec27 = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let dec28 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();

        let cd27 = active_countdown(&db, dec27);
        let cd28 = active_countdown(&db, dec28);
        assert!(wrapped_countdown_is_unseen(&cfg, cd27, dec27));
        assert!(!wrapped_countdown_is_unseen(&cfg, None, dec27));

        // Opening Dec 27 stops the pulse for the rest of that day, but Dec 28 pulses again.
        cfg.last_wrapped_countdown_viewed_day = Some(countdown_day_key(dec27));
        assert!(!wrapped_countdown_is_unseen(&cfg, cd27, dec27));
        assert!(wrapped_countdown_is_unseen(&cfg, cd28, dec28));

        cfg.last_wrapped_countdown_viewed_day = Some(countdown_day_key(dec28));
        assert!(!wrapped_countdown_is_unseen(&cfg, cd28, dec28));
    }

    #[test]
    fn countdown_pulse_intensity_stays_in_unit_range() {
        for tick in [0, 1, 19, 38, 57, 76, 114] {
            let p = countdown_pulse_intensity(tick);
            assert!((0.0..=1.0).contains(&p), "pulse {p} at tick {tick}");
        }
        assert!(countdown_pulse_intensity(0) < 0.01);
        assert!(countdown_pulse_intensity(38) > 0.99);
    }
}
