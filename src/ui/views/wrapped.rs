use std::collections::HashMap;
use std::path::PathBuf;

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, column, container, image, mouse_area, row, scrollable, stack, text, Space};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Size};

use crate::app::{AppState, Message};
use crate::audio::PlaybackState;
use crate::ui::{icons, theme};
use crate::wrapped::{
    format_comma_u64, format_duration_hm, format_pretty_date, fun_time_comparison,
    WrappedSnapshot, WRAPPED_SLIDE_COUNT,
};

// ── Active Modal State (Owned by AppState while Wrapped is open) ─────────────

#[derive(Debug, Clone)]
pub struct WrappedState {
    pub snapshot: WrappedSnapshot,
    pub slide_index: usize,
    /// Step within an interactive #5 -> #1 countdown slide (0 = #5 .. 4 = #1).
    pub countdown_step: usize,
    /// When true on a #1 countdown step, displays the click-to-reveal "#1 Drumroll" splash.
    pub drumroll_pending: bool,
    pub tick: u32,
    pub slide_ticks: u32,
    pub soundtrack_enabled: bool,
    pub playlist_created: Option<(String, usize)>,
    pub poster_status: Option<String>,
    /// Pre-loaded downscaled cover art handles for Top Tracks / Artists / Albums / Seasons.
    /// Populated once when Wrapped opens and dropped on close (zero per-frame decoding).
    pub cover_handles: HashMap<PathBuf, image::Handle>,
    /// Pre-masked circular vinyl covers for Top Tracks (anti-aliased disc + center spindle hole).
    pub circular_cover_handles: HashMap<PathBuf, image::Handle>,
    /// Raw bytes for the #1 cover art, kept for SVG/PNG poster export.
    pub hero_cover_bytes: Option<Vec<u8>>,
}

/// Pre-renders a square album cover into a crisp anti-aliased circular vinyl single disc
/// with a subtle dark rim and center spindle hole (executed once on Wrapped open).
fn make_circular_vinyl_handle(bytes: &[u8]) -> Option<image::Handle> {
    let img = ::image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    let side = w.min(h);
    let x0 = (w - side) / 2;
    let y0 = (h - side) / 2;
    let cropped = img.crop_imm(x0, y0, side, side);
    let target = 240u32;
    let resized = cropped.resize_exact(target, target, ::image::imageops::FilterType::Triangle);
    let mut rgba = resized.to_rgba8();

    let center = (target as f32 - 1.0) * 0.5;
    let outer_r = center - 1.0;
    let rim_r = outer_r - 5.5;
    let spindle_ring_r = 15.0f32;
    let spindle_hole_r = 7.5f32;

    for (px, py, pixel) in rgba.enumerate_pixels_mut() {
        let dx = px as f32 - center;
        let dy = py as f32 - center;
        let dist = (dx * dx + dy * dy).sqrt();

        if dist > outer_r + 1.0 {
            pixel.0[3] = 0;
        } else if dist > outer_r - 0.8 {
            let alpha = ((outer_r + 1.0 - dist) / 1.8).clamp(0.0, 1.0);
            pixel.0 = [22, 24, 32, (alpha * 255.0) as u8];
        } else if dist > rim_r {
            // Subtle dark vinyl rim framing the label/cover art
            pixel.0 = [22, 24, 32, 245];
        } else if dist < spindle_hole_r - 0.8 {
            pixel.0[3] = 0;
        } else if dist < spindle_hole_r + 0.8 {
            let alpha = ((dist - (spindle_hole_r - 0.8)) / 1.6).clamp(0.0, 1.0);
            pixel.0 = [26, 28, 36, (alpha * 245.0) as u8];
        } else if dist < spindle_ring_r {
            pixel.0 = [26, 28, 36, 235];
        }
    }

    Some(image::Handle::from_rgba(target, target, rgba.into_raw()))
}

impl WrappedState {
    pub fn new(snapshot: WrappedSnapshot) -> Self {
        let mut paths_to_load: Vec<PathBuf> = Vec::new();
        let mut song_circle_paths: std::collections::HashSet<PathBuf> =
            std::collections::HashSet::new();
        for t in snapshot.top_tracks.iter().take(5) {
            song_circle_paths.insert(t.path.clone());
            if !paths_to_load.contains(&t.path) {
                paths_to_load.push(t.path.clone());
            }
        }
        for a in snapshot.top_artists.iter().take(5) {
            for opt in [&a.top_track_path, &a.preview_track_path] {
                if let Some(ref p) = opt {
                    if !paths_to_load.contains(p) {
                        paths_to_load.push(p.clone());
                    }
                }
            }
            for p in a.album_cover_paths.iter().take(4) {
                if !paths_to_load.contains(p) {
                    paths_to_load.push(p.clone());
                }
            }
        }
        for al in snapshot.top_albums.iter().take(5) {
            for opt in [&al.sample_track_path, &al.preview_track_path] {
                if let Some(ref p) = opt {
                    if !paths_to_load.contains(p) {
                        paths_to_load.push(p.clone());
                    }
                }
            }
        }
        for sea in snapshot.seasonal_top.iter().take(4) {
            if let Some(ref p) = sea.sample_track_path {
                if !paths_to_load.contains(p) {
                    paths_to_load.push(p.clone());
                }
            }
        }

        let mut cover_handles = HashMap::new();
        let mut circular_cover_handles = HashMap::new();
        let mut hero_cover_bytes: Option<Vec<u8>> = None;
        let hero_path = snapshot.top_tracks.first().map(|t| t.path.clone());

        for path in paths_to_load {
            if let Some(bytes) = crate::library::scanner::load_cover(&path) {
                if hero_cover_bytes.is_none() && hero_path.as_ref() == Some(&path) {
                    hero_cover_bytes = Some(bytes.clone());
                }
                if song_circle_paths.contains(&path) {
                    if let Some(circle_handle) = make_circular_vinyl_handle(&bytes) {
                        circular_cover_handles.insert(path.clone(), circle_handle);
                    }
                }
                cover_handles.insert(path, image::Handle::from_bytes(bytes));
            }
        }
        if hero_cover_bytes.is_none() {
            if let Some(first_path) = snapshot
                .top_albums
                .first()
                .and_then(|a| a.sample_track_path.as_ref())
            {
                if let Some(bytes) = crate::library::scanner::load_cover(first_path) {
                    hero_cover_bytes = Some(bytes);
                }
            }
        }

        Self {
            snapshot,
            slide_index: 0,
            countdown_step: 0,
            drumroll_pending: false,
            tick: 0,
            slide_ticks: 0,
            soundtrack_enabled: true,
            playlist_created: None,
            poster_status: None,
            cover_handles,
            circular_cover_handles,
            hero_cover_bytes,
        }
    }

    /// Number of countdown beats on `slide` (0 for non-countdown slides).
    /// Slides 11 (Top Songs), 13 (Top Albums), 15 (Top Artists) count down #5 -> #1.
    pub fn countdown_len_for_slide(&self, slide: usize) -> usize {
        match slide {
            11 => self.snapshot.top_tracks.len().min(5),
            13 => self.snapshot.top_albums.len().min(5),
            15 => self.snapshot.top_artists.len().min(5),
            _ => 0,
        }
    }

    /// Item index (0 = #1 .. 4 = #5) for the current countdown step.
    pub fn current_countdown_item_index(&self) -> usize {
        let len = self.countdown_len_for_slide(self.slide_index);
        if len == 0 {
            return 0;
        }
        let step = self.countdown_step.min(len - 1);
        len - 1 - step
    }

    /// True while waiting for the user to click to unveil #1 on a countdown slide.
    pub fn is_showing_drumroll(&self) -> bool {
        self.drumroll_pending && self.countdown_len_for_slide(self.slide_index) > 0
    }

    /// Returns the exact song path that should play for the current slide + countdown step.
    pub fn featured_track_for_current(&self) -> Option<PathBuf> {
        let s = &self.snapshot;
        match self.slide_index {
            // Slides 0..=3: Warm-up soundtrack (#3 track)
            0..=3 => s
                .top_tracks
                .get(2)
                .or_else(|| s.top_tracks.get(1))
                .or_else(|| s.top_tracks.first())
                .map(|t| t.path.clone()),
            // Slides 4..=5: Genre Universe & Deep Dive (#4 track)
            4..=5 => s
                .top_tracks
                .get(3)
                .or_else(|| s.top_tracks.get(1))
                .or_else(|| s.top_tracks.first())
                .map(|t| t.path.clone()),
            // Slides 6..=10: Time Machine, Habits, Archetype & Top-5 Preamble (#2 track)
            6..=10 => s
                .top_tracks
                .get(1)
                .or_else(|| s.top_tracks.first())
                .map(|t| t.path.clone()),
            // Slide 11: TOP 5 SONGS COUNTDOWN (#5 -> #4 -> #3 -> #2 -> #1!)
            11 => {
                let idx = self.current_countdown_item_index();
                s.top_tracks
                    .get(idx)
                    .or_else(|| s.top_tracks.first())
                    .map(|t| t.path.clone())
            }
            // Slide 12: Top 5 Songs Recap (#1 song stays rolling!)
            12 => s.top_tracks.first().map(|t| t.path.clone()),
            // Slide 13: TOP 5 ALBUMS COUNTDOWN (#5 -> #4 -> #3 -> #2 -> #1!)
            13 => {
                let idx = self.current_countdown_item_index();
                s.top_albums
                    .get(idx)
                    .and_then(|al| al.preview_track_path.clone().or_else(|| al.sample_track_path.clone()))
                    .or_else(|| s.top_tracks.first().map(|t| t.path.clone()))
            }
            // Slide 14: Top 5 Albums Cover Wall (#1 album preview song stays rolling!)
            14 => s
                .top_albums
                .first()
                .and_then(|al| al.preview_track_path.clone().or_else(|| al.sample_track_path.clone()))
                .or_else(|| s.top_tracks.first().map(|t| t.path.clone())),
            // Slide 15: TOP 5 ARTISTS COUNTDOWN (#5 -> #4 -> #3 -> #2 -> #1!)
            15 => {
                let idx = self.current_countdown_item_index();
                s.top_artists
                    .get(idx)
                    .and_then(|a| a.preview_track_path.clone().or_else(|| a.top_track_path.clone()))
                    .or_else(|| s.top_tracks.first().map(|t| t.path.clone()))
            }
            // Slide 16: Top 5 Artists Podium (#1 artist preview song stays rolling!)
            16 => s
                .top_artists
                .first()
                .and_then(|a| a.preview_track_path.clone().or_else(|| a.top_track_path.clone()))
                .or_else(|| s.top_tracks.first().map(|t| t.path.clone())),
            // Slide 17: Grand Finale (#1 song anthem!)
            _ => s.top_tracks.first().map(|t| t.path.clone()),
        }
    }

    pub fn entrance_progress(&self) -> f32 {
        let t = (self.slide_ticks as f32 / 24.0).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn cover_for(&self, path: Option<&PathBuf>) -> image::Handle {
        path.and_then(|p| self.cover_handles.get(p).cloned())
            .unwrap_or_else(icons::placeholder_handle)
    }

    pub fn circular_cover_for(&self, path: Option<&PathBuf>) -> image::Handle {
        path.and_then(|p| {
            self.circular_cover_handles
                .get(p)
                .cloned()
                .or_else(|| self.cover_handles.get(p).cloned())
        })
        .unwrap_or_else(icons::placeholder_handle)
    }
}

// ── 18 Distinct Generative Canvas Backgrounds ────────────────────────────────

struct WrappedBackdropCanvas {
    slide: usize,
    countdown_is_first: bool,
    tick: u32,
    bass: f32,
}

impl canvas::Program<Message> for WrappedBackdropCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let t = self.tick as f32 * 0.025;
        let pulse = 1.0 + self.bass.clamp(0.0, 1.0) * 0.24;

        match self.slide {
            0 => draw_bg_pulsing_ripples(&mut frame, w, h, t, pulse),
            1 => draw_bg_starfield_warp(&mut frame, w, h, t, pulse),
            2 => draw_bg_aurora_ribbons(&mut frame, w, h, t, pulse),
            3 => draw_bg_heartbeat_seismograph(&mut frame, w, h, t, pulse),
            4 => draw_bg_floating_prism_bokeh(&mut frame, w, h, t, pulse),
            5 => draw_bg_kaleidoscope_mandala(&mut frame, w, h, t, pulse),
            6 => draw_bg_vinyl_grooves(&mut frame, w, h, t, pulse),
            7 => draw_bg_chrono_portal(&mut frame, w, h, t, pulse),
            8 => draw_bg_constellation_net(&mut frame, w, h, t, pulse),
            9 => draw_bg_firefly_confetti(&mut frame, w, h, t, pulse),
            10 => draw_bg_stage_spotlights(&mut frame, w, h, t, pulse),
            11 => {
                if self.countdown_is_first {
                    draw_bg_golden_sunburst(&mut frame, w, h, t, pulse);
                } else {
                    draw_bg_audio_rain(&mut frame, w, h, t, pulse);
                }
            }
            12 => draw_bg_audio_rain(&mut frame, w, h, t, pulse),
            13 => {
                if self.countdown_is_first {
                    draw_bg_golden_sunburst(&mut frame, w, h, t, pulse);
                } else {
                    draw_bg_diamond_lattice(&mut frame, w, h, t, pulse);
                }
            }
            14 => draw_bg_diamond_lattice(&mut frame, w, h, t, pulse),
            15 => {
                if self.countdown_is_first {
                    draw_bg_golden_sunburst(&mut frame, w, h, t, pulse);
                } else {
                    draw_bg_aurora_curtains(&mut frame, w, h, t, pulse);
                }
            }
            16 => draw_bg_synthwave_grid(&mut frame, w, h, t, pulse),
            _ => draw_bg_finale_celebration(&mut frame, w, h, t, pulse),
        }

        vec![frame.into_geometry()]
    }
}

fn draw_bg_pulsing_ripples(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let c1 = Point::new(w * 0.5, h * 0.48);
    let max_r = w.max(h) * 0.68;
    for i in 0..9 {
        let phase = ((t * 0.22 + i as f32 / 9.0) % 1.0).clamp(0.0, 1.0);
        let r = (phase * max_r) * pulse;
        let alpha = (1.0 - phase) * 0.16;
        let col = if i % 2 == 0 { theme::accent() } else { theme::blue() };
        frame.stroke(
            &Path::circle(c1, r),
            Stroke::default()
                .with_color(theme::with_alpha(col, alpha))
                .with_width(2.0),
        );
    }
    for step in (1..=5).rev() {
        let frac = step as f32 / 5.0;
        frame.fill(
            &Path::circle(c1, w.min(h) * 0.34 * frac * pulse),
            theme::with_alpha(theme::accent(), (1.0 - frac) * 0.05 + 0.01),
        );
    }
    for i in 0..24 {
        let f = i as f32;
        let px = ((f * 131.7 + t * 0.18).sin() * 0.5 + 0.5) * w;
        let py = ((f * 79.3 + t * 0.25).cos() * 0.5 + 0.5) * h;
        let a = ((t * 1.6 + f).sin() * 0.5 + 0.5) * 0.2;
        frame.fill(
            &Path::circle(Point::new(px, py), 1.6 + (i % 3) as f32 * 0.7),
            theme::with_alpha(theme::text(), a),
        );
    }
}

fn draw_bg_starfield_warp(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let center = Point::new(w * 0.5, h * 0.45);
    let max_dist = (w * w + h * h).sqrt() * 0.58;
    for i in 0..64 {
        let f = i as f32;
        let angle = (f * 2.39996) + (t * 0.04);
        let depth = (t * 0.35 + (f * 0.173).fract()) % 1.0;
        let r0 = depth * depth * max_dist;
        let streak = (10.0 + depth * 38.0) * pulse;
        let r1 = (r0 + streak).min(max_dist);
        let p0 = Point::new(center.x + angle.cos() * r0, center.y + angle.sin() * r0);
        let p1 = Point::new(center.x + angle.cos() * r1, center.y + angle.sin() * r1);
        let col = match i % 3 {
            0 => theme::blue(),
            1 => theme::accent(),
            _ => theme::text(),
        };
        let mut b = canvas::path::Builder::new();
        b.move_to(p0);
        b.line_to(p1);
        frame.stroke(
            &b.build(),
            Stroke::default()
                .with_color(theme::with_alpha(col, depth * 0.24))
                .with_width(1.2 + depth * 1.4),
        );
    }
}

fn draw_bg_aurora_ribbons(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    for wave_idx in 0..6 {
        let mut b = canvas::path::Builder::new();
        let base_y = h * (0.18 + wave_idx as f32 * 0.13);
        let amp = (16.0 + wave_idx as f32 * 5.0) * pulse;
        let freq = 0.0055 + wave_idx as f32 * 0.0014;
        let phase = t * (0.8 + wave_idx as f32 * 0.18);
        for i in 0..=48 {
            let x = w * (i as f32 / 48.0);
            let y = base_y
                + (x * freq + phase).sin() * amp
                + (x * freq * 1.7 - phase * 0.6).cos() * (amp * 0.38);
            if i == 0 {
                b.move_to(Point::new(x, y));
            } else {
                b.line_to(Point::new(x, y));
            }
        }
        let col = match wave_idx % 3 {
            0 => theme::accent(),
            1 => theme::blue(),
            _ => theme::green(),
        };
        frame.stroke(
            &b.build(),
            Stroke::default()
                .with_color(theme::with_alpha(col, 0.14))
                .with_width(2.2),
        );
    }
}

fn draw_bg_heartbeat_seismograph(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    for row_idx in 0..3 {
        let cy = h * (0.24 + row_idx as f32 * 0.27);
        let speed = 1.4 + row_idx as f32 * 0.35;
        let mut b = canvas::path::Builder::new();
        let steps = 90;
        let col = match row_idx {
            0 => theme::green(),
            1 => theme::yellow(),
            _ => theme::blue(),
        };
        for i in 0..=steps {
            let frac = i as f32 / steps as f32;
            let x = frac * w;
            let local = ((frac * 3.0 - t * 0.18 * speed).rem_euclid(1.0) - 0.5) * 2.0;
            let spike = (-local * local * 42.0).exp() * (local * 14.0).sin() * 34.0 * pulse;
            let ripple = (x * 0.015 + t * speed).sin() * 4.0;
            let y = cy + spike + ripple;
            if i == 0 {
                b.move_to(Point::new(x, y));
            } else {
                b.line_to(Point::new(x, y));
            }
        }
        frame.stroke(
            &b.build(),
            Stroke::default()
                .with_color(theme::with_alpha(col, 0.18))
                .with_width(2.0),
        );
        let bx = ((t * 0.18 * speed) % 1.0) * w;
        frame.fill(
            &Path::circle(Point::new(bx, cy), 6.0 * pulse),
            theme::with_alpha(col, 0.22),
        );
        frame.fill(
            &Path::circle(Point::new(bx, cy), 2.5),
            theme::with_alpha(col, 0.55),
        );
    }
}

fn draw_bg_floating_prism_bokeh(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    for i in 0..14 {
        let f = i as f32;
        let cx = ((f * 73.1 + t * (0.12 + (i % 4) as f32 * 0.04)).sin() * 0.45 + 0.5) * w;
        let cy = ((f * 41.9 + t * (0.09 + (i % 3) as f32 * 0.05)).cos() * 0.42 + 0.5) * h;
        let r = (24.0 + (i % 5) as f32 * 16.0) * pulse;
        let rot = t * 0.2 * if i % 2 == 0 { 1.0 } else { -1.0 } + f;
        let col = genre_palette_color(i);
        let mut b = canvas::path::Builder::new();
        for s in 0..=6 {
            let a = rot + (s as f32 / 6.0) * std::f32::consts::TAU;
            let p = Point::new(cx + a.cos() * r, cy + a.sin() * r);
            if s == 0 {
                b.move_to(p);
            } else {
                b.line_to(p);
            }
        }
        let path = b.build();
        frame.fill(&path, theme::with_alpha(col, 0.06));
        frame.stroke(
            &path,
            Stroke::default()
                .with_color(theme::with_alpha(col, 0.16))
                .with_width(1.4),
        );
    }
}

fn draw_bg_kaleidoscope_mandala(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let center = Point::new(w * 0.5, h * 0.5);
    let axes = 10usize;
    let max_r = w.min(h) * 0.54 * pulse;
    for layer in 0..3 {
        let r = max_r * (0.45 + layer as f32 * 0.28);
        let rot = t * (0.16 - layer as f32 * 0.05) * if layer % 2 == 0 { 1.0 } else { -1.0 };
        let col = genre_palette_color(layer);
        for i in 0..axes {
            let a = rot + (i as f32 / axes as f32) * std::f32::consts::TAU;
            let a2 = a + std::f32::consts::TAU / (axes as f32 * 2.0);
            let p1 = Point::new(center.x + a.cos() * r, center.y + a.sin() * r);
            let p2 = Point::new(center.x + a2.cos() * (r * 0.62), center.y + a2.sin() * (r * 0.62));
            let mut b = canvas::path::Builder::new();
            b.move_to(center);
            b.line_to(p1);
            b.line_to(p2);
            frame.stroke(
                &b.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(col, 0.11))
                    .with_width(1.3),
            );
        }
    }
}

fn draw_bg_vinyl_grooves(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let center = Point::new(w * 0.84, h * 0.50);
    let max_r = h * 0.74;
    for i in 0..14 {
        let frac = (i as f32 + 2.0) / 16.0;
        let r = max_r * frac;
        frame.stroke(
            &Path::circle(center, r),
            Stroke::default()
                .with_color(theme::with_alpha(theme::overlay0(), 0.11))
                .with_width(1.0),
        );
        let start = t * (0.45 + (i % 3) as f32 * 0.08) + i as f32 * 0.35;
        let mut arc = canvas::path::Builder::new();
        arc.arc(canvas::path::Arc {
            center,
            radius: r,
            start_angle: iced::Radians(start),
            end_angle: iced::Radians(start + 0.55 * pulse),
        });
        let col = if i % 3 == 0 { theme::accent() } else { theme::yellow() };
        frame.stroke(
            &arc.build(),
            Stroke::default()
                .with_color(theme::with_alpha(col, 0.18))
                .with_width(1.8),
        );
    }
}

fn draw_bg_chrono_portal(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let center = Point::new(w * 0.22, h * 0.28);
    for ring in 1..=7 {
        let r = (ring as f32 * 56.0) * (1.0 + (pulse - 1.0) * 0.35);
        let dir = if ring % 2 == 0 { 1.0 } else { -1.0 };
        let start = t * 0.32 * dir + ring as f32 * 0.8;
        let mut b = canvas::path::Builder::new();
        b.arc(canvas::path::Arc {
            center,
            radius: r,
            start_angle: iced::Radians(start),
            end_angle: iced::Radians(start + 2.1),
        });
        let col = match ring % 3 {
            0 => theme::yellow(),
            1 => theme::accent(),
            _ => theme::blue(),
        };
        frame.stroke(
            &b.build(),
            Stroke::default()
                .with_color(theme::with_alpha(col, 0.14))
                .with_width(1.8),
        );
        let nx = center.x + (start + 2.1).cos() * r;
        let ny = center.y + (start + 2.1).sin() * r;
        frame.fill(&Path::circle(Point::new(nx, ny), 3.0), theme::with_alpha(col, 0.35));
    }
}

/// Slide 9: Dramatic sweeping stage spotlights & pulsing hype rings for Top 5 Preamble
fn draw_bg_stage_spotlights(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let origins = [
        (Point::new(w * 0.12, 0.0), theme::accent(), 0.7f32),
        (Point::new(w * 0.88, 0.0), theme::yellow(), -0.6f32),
        (Point::new(w * 0.50, h), theme::blue(), 0.45f32),
    ];
    for (idx, (orig, col, speed)) in origins.iter().enumerate() {
        let sweep = (t * *speed + idx as f32).sin() * 0.42;
        let base_ang = if orig.y < 1.0 {
            std::f32::consts::FRAC_PI_2 + sweep
        } else {
            -std::f32::consts::FRAC_PI_2 + sweep
        };
        let len = h * 1.25;
        let spread = 0.14 * pulse;
        let mut b = canvas::path::Builder::new();
        b.move_to(*orig);
        b.line_to(Point::new(
            orig.x + (base_ang - spread).cos() * len,
            orig.y + (base_ang - spread).sin() * len,
        ));
        b.line_to(Point::new(
            orig.x + (base_ang + spread).cos() * len,
            orig.y + (base_ang + spread).sin() * len,
        ));
        b.close();
        frame.fill(&b.build(), theme::with_alpha(*col, 0.065));
    }
    let c = Point::new(w * 0.5, h * 0.5);
    for ring in 1..=4 {
        let r = ring as f32 * 88.0 * pulse;
        frame.stroke(
            &Path::circle(c, r),
            Stroke::default()
                .with_color(theme::with_alpha(theme::accent(), 0.08))
                .with_width(1.5),
        );
    }
}

fn draw_bg_constellation_net(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let mut nodes = Vec::with_capacity(28);
    for i in 0..28 {
        let f = i as f32;
        let x = ((f * 91.3 + t * (0.22 + (i % 4) as f32 * 0.05)).sin() * 0.46 + 0.5) * w;
        let y = ((f * 67.1 + t * (0.19 + (i % 3) as f32 * 0.06)).cos() * 0.44 + 0.5) * h;
        nodes.push(Point::new(x, y));
    }
    let max_d = 165.0;
    for i in 0..nodes.len() {
        for j in (i + 1)..nodes.len() {
            let dx = nodes[i].x - nodes[j].x;
            let dy = nodes[i].y - nodes[j].y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < max_d {
                let alpha = (1.0 - dist / max_d) * 0.18;
                let mut b = canvas::path::Builder::new();
                b.move_to(nodes[i]);
                b.line_to(nodes[j]);
                frame.stroke(
                    &b.build(),
                    Stroke::default()
                        .with_color(theme::with_alpha(theme::blue(), alpha))
                        .with_width(1.1),
                );
            }
        }
        let col = if i % 2 == 0 { theme::accent() } else { theme::green() };
        frame.fill(&Path::circle(nodes[i], 2.4 * pulse), theme::with_alpha(col, 0.35));
    }
}

fn draw_bg_diamond_lattice(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let spacing = 74.0;
    let drift = (t * 14.0) % spacing;
    let cols = (w / spacing) as i32 + 3;
    let rows = (h / spacing) as i32 + 3;
    for r in -1..rows {
        for c in -1..cols {
            let cx = c as f32 * spacing + if r % 2 == 0 { 0.0 } else { spacing * 0.5 } + drift;
            let cy = r as f32 * (spacing * 0.65);
            let wave = (c as f32 * 0.6 + r as f32 * 0.5 - t * 1.1).sin() * 0.5 + 0.5;
            let size = (10.0 + wave * 14.0) * pulse;
            let mut b = canvas::path::Builder::new();
            b.move_to(Point::new(cx, cy - size));
            b.line_to(Point::new(cx + size, cy));
            b.line_to(Point::new(cx, cy + size));
            b.line_to(Point::new(cx - size, cy));
            b.close();
            let col = if (r + c) % 2 == 0 { theme::accent() } else { theme::blue() };
            frame.stroke(
                &b.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(col, 0.05 + wave * 0.11))
                    .with_width(1.2),
            );
        }
    }
}

fn draw_bg_golden_sunburst(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let center = Point::new(w * 0.5, h * 0.46);
    let gold = Color::from_rgb(0.98, 0.80, 0.28);
    let ray_len = w.max(h) * 0.78;
    let rays = 14;
    for i in 0..rays {
        let base_a = t * 0.12 + (i as f32 / rays as f32) * std::f32::consts::TAU;
        let spread = 0.075 * pulse;
        let mut b = canvas::path::Builder::new();
        b.move_to(center);
        b.line_to(Point::new(
            center.x + (base_a - spread).cos() * ray_len,
            center.y + (base_a - spread).sin() * ray_len,
        ));
        b.line_to(Point::new(
            center.x + (base_a + spread).cos() * ray_len,
            center.y + (base_a + spread).sin() * ray_len,
        ));
        b.close();
        let col = if i % 2 == 0 { gold } else { theme::accent() };
        frame.fill(&b.build(), theme::with_alpha(col, 0.065));
    }
    for i in 0..24 {
        let f = i as f32;
        let x = ((f * 53.7).sin() * 0.5 + 0.5) * w;
        let y = (1.0 - ((t * 0.12 + f * 0.19).fract())) * h;
        frame.fill(
            &Path::circle(Point::new(x, y), 2.4 * pulse),
            theme::with_alpha(gold, 0.3),
        );
    }
}

fn draw_bg_audio_rain(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let cols = 28;
    let step = w / cols as f32;
    for i in 0..cols {
        let f = i as f32;
        let x = step * (f + 0.5);
        let speed = 0.18 + (i % 5) as f32 * 0.05;
        let y = ((t * speed + (f * 0.37).fract()) % 1.25 - 0.15) * h;
        let len = (42.0 + (i % 4) as f32 * 24.0) * pulse;
        let col = if i % 3 == 0 {
            theme::accent()
        } else if i % 3 == 1 {
            theme::blue()
        } else {
            theme::green()
        };
        frame.fill_rectangle(
            Point::new(x - 1.5, y),
            Size::new(3.0, len),
            theme::with_alpha(col, 0.13),
        );
        frame.fill(
            &Path::circle(Point::new(x, y + len), 2.6),
            theme::with_alpha(col, 0.3),
        );
    }
}

fn draw_bg_aurora_curtains(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let strips = 36;
    let strip_w = w / strips as f32;
    for i in 0..strips {
        let f = i as f32;
        let x = f * strip_w;
        let sway = (f * 0.28 + t * 0.9).sin() * 0.5 + 0.5;
        let curtain_h = (h * (0.28 + sway * 0.42)) * pulse;
        let top_y = (f * 0.19 - t * 0.5).cos() * 28.0 + 18.0;
        let col = if i % 3 == 0 {
            theme::green()
        } else if i % 3 == 1 {
            theme::blue()
        } else {
            theme::accent()
        };
        frame.fill_rectangle(
            Point::new(x, top_y),
            Size::new(strip_w * 0.85, curtain_h),
            theme::with_alpha(col, 0.045 + sway * 0.05),
        );
    }
}

fn draw_bg_synthwave_grid(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let horizon_y = h * 0.56;
    let vp = Point::new(w * 0.5, horizon_y);
    let mut hb = canvas::path::Builder::new();
    hb.move_to(Point::new(0.0, horizon_y));
    hb.line_to(Point::new(w, horizon_y));
    frame.stroke(
        &hb.build(),
        Stroke::default()
            .with_color(theme::with_alpha(theme::accent(), 0.28 * pulse))
            .with_width(2.0),
    );
    for i in -8..=8 {
        let bottom_x = w * 0.5 + i as f32 * (w * 0.14);
        let mut b = canvas::path::Builder::new();
        b.move_to(vp);
        b.line_to(Point::new(bottom_x, h));
        frame.stroke(
            &b.build(),
            Stroke::default()
                .with_color(theme::with_alpha(theme::blue(), 0.14))
                .with_width(1.2),
        );
    }
    for i in 0..9 {
        let raw = ((i as f32 / 9.0) + (t * 0.18)) % 1.0;
        let depth = raw * raw;
        let y = horizon_y + depth * (h - horizon_y);
        let mut b = canvas::path::Builder::new();
        b.move_to(Point::new(0.0, y));
        b.line_to(Point::new(w, y));
        frame.stroke(
            &b.build(),
            Stroke::default()
                .with_color(theme::with_alpha(theme::accent(), 0.06 + depth * 0.16))
                .with_width(1.2),
        );
    }
}

fn draw_bg_firefly_confetti(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let gold = Color::from_rgb(0.98, 0.80, 0.28);
    for i in 0..38 {
        let f = i as f32;
        let sway = (t * 0.9 + f * 1.7).sin() * 26.0;
        let x = (((f * 137.5) % 100.0) / 100.0) * w + sway;
        let speed = 0.09 + (i % 5) as f32 * 0.03;
        let y = (1.0 - ((t * speed + f * 0.23).fract())) * h;
        let twinkle = (t * 2.4 + f * 3.1).sin() * 0.5 + 0.5;
        let col = match i % 4 {
            0 => gold,
            1 => theme::accent(),
            2 => theme::green(),
            _ => theme::blue(),
        };
        let r = (2.0 + (i % 3) as f32 * 1.4) * pulse;
        frame.fill(&Path::circle(Point::new(x, y), r * 2.2), theme::with_alpha(col, 0.06 * twinkle));
        frame.fill(&Path::circle(Point::new(x, y), r), theme::with_alpha(col, 0.15 + 0.22 * twinkle));
    }
}

fn draw_bg_finale_celebration(frame: &mut Frame, w: f32, h: f32, t: f32, pulse: f32) {
    let gold = Color::from_rgb(0.98, 0.80, 0.28);

    // 1. Soft celebratory radial aura behind the grand finale stage
    let center = Point::new(w * 0.5, h * 0.44);
    for step in (1..=4).rev() {
        let frac = step as f32 / 4.0;
        let r = w.max(h) * 0.42 * frac * pulse;
        let col = if step % 2 == 0 { gold } else { theme::accent() };
        frame.fill(
            &Path::circle(center, r),
            theme::with_alpha(col, (1.0 - frac) * 0.04 + 0.012),
        );
    }

    // 2. Three staggered New Year's starburst fireworks blooming in the outer corners
    let bursts: [(f32, f32, f32, Color); 3] = [
        (0.14, 0.22, 0.0, gold),
        (0.86, 0.20, 0.34, theme::accent()),
        (0.84, 0.78, 0.67, theme::blue()),
    ];
    for (bx, by, offset, col) in bursts {
        let cycle = ((t * 0.26 + offset) % 1.0).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - cycle).powi(3);
        let fade = (1.0 - cycle).powf(1.3);
        let origin = Point::new(w * bx, h * by);
        let max_r = w.min(h) * 0.24 * pulse;

        // Subtle expanding shockwave ring
        frame.stroke(
            &Path::circle(origin, ease * max_r * 0.85),
            Stroke::default()
                .with_color(theme::with_alpha(col, fade * 0.14))
                .with_width(1.4),
        );

        let rays = 14usize;
        for r_idx in 0..rays {
            let angle = (r_idx as f32 / rays as f32) * std::f32::consts::TAU + offset * 4.0;
            let r_outer = ease * max_r * (0.72 + (r_idx % 3) as f32 * 0.14);
            let r_inner = (r_outer - 22.0 * (1.0 - cycle * 0.5)).max(4.0);
            let gravity = cycle * cycle * 24.0;

            let p0 = Point::new(
                origin.x + angle.cos() * r_inner,
                origin.y + angle.sin() * r_inner + gravity * 0.45,
            );
            let p1 = Point::new(
                origin.x + angle.cos() * r_outer,
                origin.y + angle.sin() * r_outer + gravity,
            );
            let mut b = canvas::path::Builder::new();
            b.move_to(p0);
            b.line_to(p1);
            let spark_col = if r_idx % 2 == 0 { col } else { theme::text() };
            frame.stroke(
                &b.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(spark_col, fade * 0.34))
                    .with_width(1.8),
            );
            frame.fill(
                &Path::circle(p1, 2.2),
                theme::with_alpha(spark_col, fade * 0.55),
            );
        }
    }

    // 3. Drifting celebratory confetti ribbons falling gently across the frame
    for i in 0..34 {
        let f = i as f32;
        let sway = (t * 1.1 + f * 1.9).sin() * 22.0;
        let x = (((f * 97.3) % 100.0) / 100.0) * w + sway;
        let speed = 0.08 + (i % 5) as f32 * 0.025;
        let y = ((t * speed + f * 0.29).fract()) * h;
        let spin = t * 2.2 + f * 1.3;
        let col = match i % 5 {
            0 => gold,
            1 => theme::accent(),
            2 => theme::blue(),
            3 => theme::green(),
            _ => theme::red(),
        };
        let len = 5.5 + (i % 3) as f32 * 2.5;
        let mut rib = canvas::path::Builder::new();
        rib.move_to(Point::new(x - spin.cos() * len, y - spin.sin() * len));
        rib.line_to(Point::new(x + spin.cos() * len, y + spin.sin() * len));
        frame.stroke(
            &rib.build(),
            Stroke::default()
                .with_color(theme::with_alpha(col, 0.26))
                .with_width(2.6),
        );
    }
}

// ── Rich Visual Data & Visualizer Canvases ───────────────────────────────────

struct MonthlyWaveCanvas {
    monthly: [f64; 12],
    progress: f32,
}

impl canvas::Program<Message> for MonthlyWaveCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let max_val = self.monthly.iter().copied().fold(0.0f64, f64::max).max(1.0);
        let peak_idx = self
            .monthly
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
            .unwrap_or(0);

        let pad_x = 12.0;
        let pad_top = 12.0;
        let pad_bottom = 8.0;
        let usable_w = (w - pad_x * 2.0).max(10.0);
        let usable_h = (h - pad_top - pad_bottom).max(10.0);

        for step in 0..=2 {
            let y = pad_top + usable_h * (step as f32 / 2.0);
            let mut b = canvas::path::Builder::new();
            b.move_to(Point::new(pad_x, y));
            b.line_to(Point::new(w - pad_x, y));
            frame.stroke(
                &b.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(theme::overlay0(), 0.22))
                    .with_width(1.0),
            );
        }

        let slot_w = usable_w / 12.0;
        let bar_w = (slot_w * 0.62).max(8.0);
        for (i, &mins) in self.monthly.iter().enumerate() {
            let frac = ((mins / max_val) as f32 * self.progress).clamp(0.0, 1.0);
            let bar_h = (frac * usable_h).max(if mins > 0.0 { 4.0 } else { 2.0 });
            let x = pad_x + i as f32 * slot_w + (slot_w - bar_w) * 0.5;
            let y = pad_top + usable_h - bar_h;

            let bar_color = if i == peak_idx && mins > 0.0 {
                theme::accent()
            } else if mins > 0.0 {
                theme::with_alpha(theme::blue(), 0.78)
            } else {
                theme::with_alpha(theme::surface0(), 0.6)
            };

            frame.fill_rectangle(Point::new(x, y), Size::new(bar_w, bar_h), bar_color);
            if i == peak_idx && mins > 0.0 {
                frame.fill_rectangle(
                    Point::new(x, y),
                    Size::new(bar_w, 3.0_f32.min(bar_h)),
                    theme::yellow(),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

struct WeekdayBarCanvas {
    weekdays: [f64; 7],
    progress: f32,
}

impl canvas::Program<Message> for WeekdayBarCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let max_val = self.weekdays.iter().copied().fold(0.0f64, f64::max).max(1.0);
        let peak_idx = self
            .weekdays
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
            .unwrap_or(0);

        let pad_x = 14.0;
        let pad_y = 10.0;
        let usable_w = (w - pad_x * 2.0).max(10.0);
        let usable_h = (h - pad_y * 2.0).max(10.0);
        let slot_w = usable_w / 7.0;
        let bar_w = (slot_w * 0.54).max(12.0);

        for (i, &mins) in self.weekdays.iter().enumerate() {
            let frac = ((mins / max_val) as f32 * self.progress).clamp(0.0, 1.0);
            let bar_h = (frac * usable_h).max(4.0);
            let x = pad_x + i as f32 * slot_w + (slot_w - bar_w) * 0.5;
            let y = pad_y + usable_h - bar_h;
            let col = if i == peak_idx {
                theme::accent()
            } else if i >= 5 {
                theme::green()
            } else {
                theme::with_alpha(theme::blue(), 0.78)
            };
            frame.fill_rectangle(Point::new(x, y), Size::new(bar_w, bar_h), col);
        }
        vec![frame.into_geometry()]
    }
}

struct YearHeatmapCanvas {
    daily_minutes: Vec<(u32, f64)>,
    days_in_year: u32,
    progress: f32,
}

impl canvas::Program<Message> for YearHeatmapCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cols = 53usize;
        let rows = 7usize;
        let gap = 2.5f32;
        let cell_w = ((bounds.width - gap * (cols as f32 - 1.0)) / cols as f32).max(2.0);
        let cell_h = ((bounds.height - gap * (rows as f32 - 1.0)) / rows as f32).max(2.0);
        let cell = cell_w.min(cell_h);
        let total_w = cols as f32 * cell + (cols - 1) as f32 * gap;
        let total_h = rows as f32 * cell + (rows - 1) as f32 * gap;
        let offset_x = (bounds.width - total_w) * 0.5;
        let offset_y = (bounds.height - total_h) * 0.5;

        let mut map = HashMap::with_capacity(self.daily_minutes.len());
        let mut max_m = 1.0f64;
        for &(ord, mins) in &self.daily_minutes {
            map.insert(ord, mins);
            if mins > max_m {
                max_m = mins;
            }
        }

        let visible_days = ((self.days_in_year as f32) * self.progress.clamp(0.15, 1.0)) as u32;
        for day in 1..=self.days_in_year {
            let idx = (day - 1) as usize;
            let c = idx / 7;
            let r = idx % 7;
            let x = offset_x + c as f32 * (cell + gap);
            let y = offset_y + r as f32 * (cell + gap);

            let color = if day <= visible_days {
                if let Some(&mins) = map.get(&day) {
                    if mins > 0.0 {
                        let intensity = ((mins / max_m).sqrt() as f32).clamp(0.22, 1.0);
                        theme::with_alpha(theme::accent(), intensity)
                    } else {
                        theme::with_alpha(theme::surface0(), 0.7)
                    }
                } else {
                    theme::with_alpha(theme::surface0(), 0.55)
                }
            } else {
                theme::with_alpha(theme::surface0(), 0.25)
            };
            frame.fill_rectangle(Point::new(x, y), Size::new(cell, cell), color);
        }
        vec![frame.into_geometry()]
    }
}

struct GenreDonutCanvas {
    shares: Vec<(f32, Color)>,
    progress: f32,
}

impl canvas::Program<Message> for GenreDonutCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let outer_r = (bounds.width.min(bounds.height) * 0.45).max(20.0);
        let inner_r = outer_r * 0.58;
        let total_sweep = 2.0 * std::f32::consts::PI * self.progress.clamp(0.05, 1.0);

        frame.fill(
            &Path::circle(center, outer_r),
            theme::with_alpha(theme::surface0(), 0.6),
        );

        let mut start = -std::f32::consts::FRAC_PI_2;
        let sum: f32 = self.shares.iter().map(|(s, _)| *s).sum::<f32>().max(0.01);
        for &(share, color) in &self.shares {
            let sweep = (share / sum) * total_sweep;
            if sweep <= 0.005 {
                continue;
            }
            let end = start + sweep;
            let mut b = canvas::path::Builder::new();
            b.move_to(center);
            b.arc(canvas::path::Arc {
                center,
                radius: outer_r,
                start_angle: iced::Radians(start),
                end_angle: iced::Radians(end),
            });
            b.line_to(center);
            frame.fill(&b.build(), color);
            start = end;
        }

        frame.fill(&Path::circle(center, inner_r), theme::mantle());
        frame.stroke(
            &Path::circle(center, inner_r),
            Stroke::default()
                .with_color(theme::with_alpha(theme::surface0(), 0.9))
                .with_width(1.5),
        );
        vec![frame.into_geometry()]
    }
}

/// Slide 6: Full 360-Degree Vintage Era Chronometer Clock (Rewinds Back Through Time!)
struct MusicalAgeClockCanvas {
    era_year: u32,
    wrapped_year: u32,
    progress: f32,
    tick: u32,
}

impl canvas::Program<Message> for MusicalAgeClockCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let radius = (bounds.width.min(bounds.height) * 0.45).max(40.0);
        let center = Point::new(cx, cy);

        // Outer ambient watch glow & dark dial face
        frame.fill(
            &Path::circle(center, radius * 1.06),
            theme::with_alpha(theme::accent(), 0.1),
        );
        frame.fill(&Path::circle(center, radius), theme::mantle());
        // Double bezel rings
        frame.stroke(
            &Path::circle(center, radius),
            Stroke::default()
                .with_color(theme::with_alpha(theme::accent(), 0.78))
                .with_width(3.0),
        );
        frame.stroke(
            &Path::circle(center, radius - 7.0),
            Stroke::default()
                .with_color(theme::with_alpha(theme::overlay0(), 0.35))
                .with_width(1.2),
        );

        // How far back in time we rewound (12 o'clock = wrapped_year, counterclockwise = earlier decades)
        let years_back = self.wrapped_year.saturating_sub(self.era_year) as f32;
        let target_rewind_rad = ((years_back / 70.0).clamp(0.06, 0.92)) * std::f32::consts::TAU;
        let top_12 = -std::f32::consts::FRAC_PI_2;
        let hour_angle = top_12 - target_rewind_rad * self.progress;
        // Minute hand spins faster counterclockwise during rewind, then settles gracefully
        let minute_angle = top_12 - (std::f32::consts::TAU * 2.0 + target_rewind_rad * 3.0) * self.progress;

        // Translucent time-travel swept wedge from 12 o'clock counterclockwise to hour_angle
        if target_rewind_rad * self.progress > 0.05 {
            let mut wedge = canvas::path::Builder::new();
            wedge.move_to(center);
            wedge.arc(canvas::path::Arc {
                center,
                radius: radius - 10.0,
                start_angle: iced::Radians(hour_angle),
                end_angle: iced::Radians(top_12),
            });
            wedge.line_to(center);
            frame.fill(&wedge.build(), theme::with_alpha(theme::accent(), 0.14));
        }

        // 60 fine minute ticks + 12 bold hour/era ticks around the full 360-degree clock face
        for i in 0..60 {
            let a = top_12 + (i as f32 / 60.0) * std::f32::consts::TAU;
            let is_cardinal = i % 15 == 0;
            let is_hour = i % 5 == 0;
            let r_out = radius - 11.0;
            let r_in = if is_cardinal {
                r_out - 15.0
            } else if is_hour {
                r_out - 10.0
            } else {
                r_out - 4.5
            };
            let mut tb = canvas::path::Builder::new();
            tb.move_to(Point::new(cx + a.cos() * r_in, cy + a.sin() * r_in));
            tb.line_to(Point::new(cx + a.cos() * r_out, cy + a.sin() * r_out));
            let col = if is_cardinal {
                theme::yellow()
            } else if is_hour {
                theme::accent()
            } else {
                theme::with_alpha(theme::overlay0(), 0.45)
            };
            frame.stroke(
                &tb.build(),
                Stroke::default()
                    .with_color(col)
                    .with_width(if is_cardinal {
                        3.0
                    } else if is_hour {
                        2.0
                    } else {
                        1.0
                    }),
            );
        }

        // Inner decorative chrono sub-ring
        frame.stroke(
            &Path::circle(center, radius * 0.48),
            Stroke::default()
                .with_color(theme::with_alpha(theme::blue(), 0.25))
                .with_width(1.2),
        );

        // Hour hand (thick, gold — points to your Era)
        let hour_tip = Point::new(
            cx + hour_angle.cos() * (radius * 0.56),
            cy + hour_angle.sin() * (radius * 0.56),
        );
        let mut hb = canvas::path::Builder::new();
        hb.move_to(center);
        hb.line_to(hour_tip);
        frame.stroke(
            &hb.build(),
            Stroke::default().with_color(theme::yellow()).with_width(4.5),
        );

        // Minute hand (sleek, accent)
        let min_tip = Point::new(
            cx + minute_angle.cos() * (radius * 0.76),
            cy + minute_angle.sin() * (radius * 0.76),
        );
        let mut mb = canvas::path::Builder::new();
        mb.move_to(center);
        mb.line_to(min_tip);
        frame.stroke(
            &mb.build(),
            Stroke::default().with_color(theme::accent()).with_width(3.0),
        );

        // Continuously sweeping live second hand (gives real watch-movement life!)
        let sec_angle = top_12 + (self.tick as f32 * 0.045);
        let sec_tip = Point::new(
            cx + sec_angle.cos() * (radius * 0.84),
            cy + sec_angle.sin() * (radius * 0.84),
        );
        let sec_tail = Point::new(
            cx - sec_angle.cos() * (radius * 0.18),
            cy - sec_angle.sin() * (radius * 0.18),
        );
        let mut sb = canvas::path::Builder::new();
        sb.move_to(sec_tail);
        sb.line_to(sec_tip);
        frame.stroke(
            &sb.build(),
            Stroke::default()
                .with_color(theme::with_alpha(theme::green(), 0.85))
                .with_width(1.5),
        );
        frame.fill(&Path::circle(sec_tip, 3.0), theme::green());

        // Center watch jewel hub
        frame.fill(&Path::circle(center, 8.5), theme::yellow());
        frame.fill(&Path::circle(center, 4.0), theme::base());

        vec![frame.into_geometry()]
    }
}

struct DecadeSkylineCanvas {
    decades: Vec<(u32, u32)>,
    progress: f32,
    tick: u32,
}

impl canvas::Program<Message> for DecadeSkylineCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if self.decades.is_empty() {
            return vec![frame.into_geometry()];
        }

        let w = bounds.width;
        let h = bounds.height;
        let pad_x = 24.0;
        let pad_top = 18.0;
        let pad_bot = 14.0;
        let usable_w = (w - pad_x * 2.0).max(20.0);
        let usable_h = (h - pad_top - pad_bot).max(20.0);
        let base_y = pad_top + usable_h;

        let max_c = self.decades.iter().map(|(_, c)| *c).max().unwrap_or(1).max(1) as f32;
        let n = self.decades.len();

        for step in 0..=2 {
            let y = pad_top + usable_h * (step as f32 / 2.0);
            let mut gb = canvas::path::Builder::new();
            gb.move_to(Point::new(pad_x, y));
            gb.line_to(Point::new(w - pad_x, y));
            frame.stroke(
                &gb.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(theme::overlay0(), 0.2))
                    .with_width(1.0),
            );
        }

        let mut pts = Vec::with_capacity(n);
        for (i, &(_, count)) in self.decades.iter().enumerate() {
            let x = if n == 1 {
                w * 0.5
            } else {
                pad_x + (i as f32 / (n - 1) as f32) * usable_w
            };
            let frac = ((count as f32 / max_c) * self.progress).clamp(0.03, 1.0);
            let y = base_y - frac * usable_h;
            pts.push(Point::new(x, y));
        }

        if pts.len() >= 2 {
            let mut area = canvas::path::Builder::new();
            area.move_to(Point::new(pts[0].x, base_y));
            for p in &pts {
                area.line_to(*p);
            }
            area.line_to(Point::new(pts[pts.len() - 1].x, base_y));
            area.close();
            frame.fill(&area.build(), theme::with_alpha(theme::accent(), 0.2));

            let mut ridge = canvas::path::Builder::new();
            ridge.move_to(pts[0]);
            for p in pts.iter().skip(1) {
                ridge.line_to(*p);
            }
            frame.stroke(
                &ridge.build(),
                Stroke::default().with_color(theme::accent()).with_width(3.0),
            );
        }

        let peak_idx = self
            .decades
            .iter()
            .enumerate()
            .max_by_key(|(_, (_, c))| *c)
            .map(|(i, _)| i)
            .unwrap_or(0);
        let shimmer = (self.tick as f32 * 0.08).sin() * 0.5 + 0.5;

        for (i, p) in pts.iter().enumerate() {
            let col = if i == peak_idx {
                theme::yellow()
            } else {
                genre_palette_color(i)
            };
            let mut drop = canvas::path::Builder::new();
            drop.move_to(*p);
            drop.line_to(Point::new(p.x, base_y));
            frame.stroke(
                &drop.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(col, 0.35))
                    .with_width(2.0),
            );
            let glow_r = if i == peak_idx { 10.0 + shimmer * 5.0 } else { 7.0 };
            frame.fill(&Path::circle(*p, glow_r), theme::with_alpha(col, 0.25));
            frame.fill(&Path::circle(*p, 4.5), col);
        }

        vec![frame.into_geometry()]
    }
}

struct RadialGaugeCanvas {
    fraction: f32,
    color: Color,
    progress: f32,
    tick: u32,
}

impl canvas::Program<Message> for RadialGaugeCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let r = (bounds.width.min(bounds.height) * 0.42).max(16.0);
        let start = -std::f32::consts::FRAC_PI_2;
        let sweep = (self.fraction.clamp(0.04, 1.0) * self.progress) * std::f32::consts::TAU;

        frame.stroke(
            &Path::circle(center, r),
            Stroke::default()
                .with_color(theme::with_alpha(theme::surface0(), 0.95))
                .with_width(9.0),
        );

        let mut arc = canvas::path::Builder::new();
        arc.arc(canvas::path::Arc {
            center,
            radius: r,
            start_angle: iced::Radians(start),
            end_angle: iced::Radians(start + sweep),
        });
        frame.stroke(
            &arc.build(),
            Stroke::default().with_color(self.color).with_width(9.0),
        );

        let tip_a = start + sweep;
        let tip = Point::new(center.x + tip_a.cos() * r, center.y + tip_a.sin() * r);
        let pulse = (self.tick as f32 * 0.1).sin() * 1.5 + 6.5;
        frame.fill(&Path::circle(tip, pulse), theme::with_alpha(self.color, 0.3));
        frame.fill(&Path::circle(tip, 3.8), self.color);

        vec![frame.into_geometry()]
    }
}

/// Crystal-clear 3-band segmented bar showing Heavy Rotation vs Deep Cuts
struct RotationSplitCanvas {
    top5_pct: f32,
    mid_pct: f32,
    deep_pct: f32,
    progress: f32,
}

impl canvas::Program<Message> for RotationSplitCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let sum = (self.top5_pct + self.mid_pct + self.deep_pct).max(1.0);
        let gap = 4.0f32;
        let usable_w = (w - gap * 2.0).max(10.0) * self.progress.clamp(0.05, 1.0);

        let w1 = usable_w * (self.top5_pct / sum);
        let w2 = usable_w * (self.mid_pct / sum);
        let w3 = usable_w * (self.deep_pct / sum);

        // Background track
        frame.fill_rectangle(
            Point::ORIGIN,
            Size::new(w, h),
            theme::with_alpha(theme::surface0(), 0.75),
        );

        let mut x = 0.0f32;
        if w1 > 1.0 {
            frame.fill_rectangle(Point::new(x, 0.0), Size::new(w1, h), theme::accent());
            x += w1 + gap;
        }
        if w2 > 1.0 {
            frame.fill_rectangle(Point::new(x, 0.0), Size::new(w2, h), theme::blue());
            x += w2 + gap;
        }
        if w3 > 1.0 {
            frame.fill_rectangle(Point::new(x, 0.0), Size::new(w3, h), theme::green());
        }

        vec![frame.into_geometry()]
    }
}

/// Live Audio-Reactive Mirrored Spectrum Visualizer for #5 -> #1 Countdown Stages!
struct CountdownVisualizerCanvas {
    bands: [f32; 36],
    accent_color: Color,
    tick: u32,
}

impl canvas::Program<Message> for CountdownVisualizerCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let cy = h * 0.5;
        let n = 36usize;
        let slot = w / n as f32;
        let bar_w = (slot * 0.60).max(5.0);
        let t = self.tick as f32 * 0.11;

        let mut mid = canvas::path::Builder::new();
        mid.move_to(Point::new(0.0, cy));
        mid.line_to(Point::new(w, cy));
        frame.stroke(
            &mid.build(),
            Stroke::default()
                .with_color(theme::with_alpha(self.accent_color, 0.25))
                .with_width(1.0),
        );

        for i in 0..n {
            // Symmetric mirror from center outward across full frequency spectrum
            let dist = ((i as f32 - (n as f32 * 0.5)).abs() / (n as f32 * 0.5)).clamp(0.0, 1.0);
            let band_idx = ((dist * 35.0) as usize).min(35);
            // Non-linear dynamic shaping so bass peaks punch and mids/highs dance instead of clipping flat!
            let raw = self.bands[band_idx].clamp(0.0, 1.0);
            let shaped = raw.powf(1.65) * 0.92;
            let ambient = ((t * 1.1 - dist * 5.2).sin() * 0.5 + 0.5) * 0.18 + 0.06;
            let amp = shaped.max(ambient).clamp(0.06, 0.96);

            let half_h = amp * (cy - 5.0);
            let x = i as f32 * slot + (slot - bar_w) * 0.5;
            let col = theme::lerp_color(self.accent_color, theme::blue(), dist * 0.45);

            frame.fill_rectangle(
                Point::new(x, cy - half_h),
                Size::new(bar_w, half_h * 2.0),
                theme::with_alpha(col, 0.84),
            );
            frame.fill_rectangle(
                Point::new(x, (cy - half_h - 3.5).max(1.0)),
                Size::new(bar_w, 2.5),
                theme::text(),
            );
            frame.fill_rectangle(
                Point::new(x, (cy + half_h + 1.0).min(h - 3.5)),
                Size::new(bar_w, 2.5),
                theme::with_alpha(theme::text(), 0.5),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Dramatic pulsing radial rings behind the click-to-reveal "#1 Drumroll Splash"
struct DrumrollHaloCanvas {
    tick: u32,
}

impl canvas::Program<Message> for DrumrollHaloCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let gold = Color::from_rgb(0.98, 0.80, 0.28);
        let t = self.tick as f32 * 0.08;
        let max_r = bounds.width.min(bounds.height) * 0.48;
        for i in 0..5 {
            let phase = (t * 0.38 + i as f32 / 5.0) % 1.0;
            let r = 24.0 + phase * max_r;
            let alpha = (1.0 - phase) * 0.45;
            frame.stroke(
                &Path::circle(center, r),
                Stroke::default()
                    .with_color(theme::with_alpha(gold, alpha))
                    .with_width(3.0),
            );
        }
        vec![frame.into_geometry()]
    }
}

/// Spinning Vinyl Groove Ring & Pulsing Medal Halo framing Circular Song Art (Top 5 Songs!)
struct VinylDiscFrameCanvas {
    medal: Color,
    tick: u32,
}

impl canvas::Program<Message> for VinylDiscFrameCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let r = bounds.width.min(bounds.height) * 0.49;
        let pulse = (self.tick as f32 * 0.08).sin() * 0.5 + 0.5;

        // Ambient glow behind vinyl single
        frame.fill(
            &Path::circle(c, r),
            theme::with_alpha(self.medal, 0.11 + pulse * 0.06),
        );
        // Dark vinyl outer body
        frame.fill(&Path::circle(c, r - 4.0), Color::from_rgb(0.08, 0.09, 0.12));
        // Concentric vinyl micro-grooves
        for ring in 0..4 {
            let gr = r - 7.0 - ring as f32 * 3.0;
            if gr > 12.0 {
                frame.stroke(
                    &Path::circle(c, gr),
                    Stroke::default()
                        .with_color(theme::with_alpha(theme::text(), 0.09))
                        .with_width(0.9),
                );
            }
        }
        // Rotating vinyl sheen arc
        let sheen_a = self.tick as f32 * 0.014;
        let mut arc = canvas::path::Builder::new();
        arc.arc(canvas::path::Arc {
            center: c,
            radius: r - 5.5,
            start_angle: iced::Radians(sheen_a),
            end_angle: iced::Radians(sheen_a + 0.9),
        });
        frame.stroke(
            &arc.build(),
            Stroke::default()
                .with_color(theme::with_alpha(self.medal, 0.72))
                .with_width(2.6),
        );
        // Crisp outer medal rim
        frame.stroke(
            &Path::circle(c, r - 4.0),
            Stroke::default()
                .with_color(theme::with_alpha(self.medal, 0.8))
                .with_width(2.0),
        );
        vec![frame.into_geometry()]
    }
}

/// Peeking Black Vinyl LP Disc sliding out from the right of a Square Album Jacket (Top 5 Albums!)
struct AlbumSleeveVinylCanvas {
    medal: Color,
    progress: f32,
    tick: u32,
}

impl canvas::Program<Message> for AlbumSleeveVinylCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let r = (bounds.height * 0.45).max(30.0);
        let cy = bounds.height * 0.5;
        // Slide smoothly out to the right of the 204px square jacket
        let cx = 114.0 + self.progress.clamp(0.0, 1.0) * 44.0;
        let center = Point::new(cx, cy);

        // Dark vinyl LP body
        frame.fill(&Path::circle(center, r), Color::from_rgb(0.08, 0.09, 0.12));
        // Subtle grooves
        for step in 1..=6 {
            let gr = r - step as f32 * 8.5;
            if gr > r * 0.36 {
                frame.stroke(
                    &Path::circle(center, gr),
                    Stroke::default()
                        .with_color(theme::with_alpha(theme::text(), 0.09))
                        .with_width(0.9),
                );
            }
        }
        // Subtle specular sheen on the peeking vinyl
        let sheen = -0.5 + (self.tick as f32 * 0.015).sin() * 0.18;
        let mut arc = canvas::path::Builder::new();
        arc.arc(canvas::path::Arc {
            center,
            radius: r - 12.0,
            start_angle: iced::Radians(sheen),
            end_angle: iced::Radians(sheen + 0.75),
        });
        frame.stroke(
            &arc.build(),
            Stroke::default()
                .with_color(theme::with_alpha(theme::text(), 0.18))
                .with_width(5.0),
        );
        // Outer vinyl edge rim
        frame.stroke(
            &Path::circle(center, r),
            Stroke::default()
                .with_color(theme::with_alpha(self.medal, 0.55))
                .with_width(1.5),
        );
        // Colored center LP label
        frame.fill(&Path::circle(center, r * 0.34), theme::with_alpha(self.medal, 0.85));
        frame.fill(&Path::circle(center, 5.0), theme::base());

        vec![frame.into_geometry()]
    }
}

struct KineticArchetypeCanvas {
    kind_id: String,
    tick: u32,
    bass: f32,
}

impl canvas::Program<Message> for KineticArchetypeCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let r = (bounds.width.min(bounds.height) * 0.44).max(30.0);
        let t = self.tick as f32 * 0.032;
        let pulse = 1.0 + self.bass.clamp(0.0, 1.0) * 0.18;

        for step in (1..=4).rev() {
            let frac = step as f32 / 4.0;
            frame.fill(
                &Path::circle(center, r * frac * 1.08 * pulse),
                theme::with_alpha(theme::accent(), (1.0 - frac) * 0.08 + 0.02),
            );
        }

        let ticks = 24usize;
        for i in 0..ticks {
            let a = (i as f32 / ticks as f32) * std::f32::consts::TAU + t * 0.15;
            let wave = ((t * 2.2 + i as f32 * 0.7).sin() * 0.5 + 0.5) * 9.0 * pulse;
            let r0 = r * 0.88;
            let r1 = r0 + 4.0 + wave;
            let mut b = canvas::path::Builder::new();
            b.move_to(Point::new(center.x + a.cos() * r0, center.y + a.sin() * r0));
            b.line_to(Point::new(center.x + a.cos() * r1, center.y + a.sin() * r1));
            let col = if i % 2 == 0 { theme::accent() } else { theme::blue() };
            frame.stroke(
                &b.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(col, 0.55))
                    .with_width(2.0),
            );
        }

        match self.kind_id.as_str() {
            "marathoner" => {
                for (lane_idx, lane_r, speed, col) in [
                    (0, r * 0.74, 1.15f32, theme::accent()),
                    (1, r * 0.52, -0.82f32, theme::yellow()),
                ] {
                    frame.stroke(
                        &Path::circle(center, lane_r),
                        Stroke::default()
                            .with_color(theme::with_alpha(col, 0.26))
                            .with_width(3.0),
                    );
                    let head = t * speed + lane_idx as f32 * 2.1;
                    let mut tail = canvas::path::Builder::new();
                    let (a0, a1) = if speed > 0.0 {
                        (head - 1.35, head)
                    } else {
                        (head, head + 1.35)
                    };
                    tail.arc(canvas::path::Arc {
                        center,
                        radius: lane_r,
                        start_angle: iced::Radians(a0),
                        end_angle: iced::Radians(a1),
                    });
                    frame.stroke(&tail.build(), Stroke::default().with_color(col).with_width(4.0));
                    let px = center.x + head.cos() * lane_r;
                    let py = center.y + head.sin() * lane_r;
                    frame.fill(&Path::circle(Point::new(px, py), 8.5 * pulse), theme::with_alpha(col, 0.3));
                    frame.fill(&Path::circle(Point::new(px, py), 4.5), col);
                }
                frame.fill(&Path::circle(center, r * 0.22 * pulse), theme::with_alpha(theme::green(), 0.28));
                frame.stroke(
                    &Path::circle(center, r * 0.22 * pulse),
                    Stroke::default().with_color(theme::green()).with_width(2.0),
                );
            }
            "repeater" => {
                let mut inf = canvas::path::Builder::new();
                let steps = 80;
                for i in 0..=steps {
                    let u = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    let denom = 1.0 + u.sin().powi(2);
                    let x = center.x + (r * 0.72 * u.cos()) / denom;
                    let y = center.y + (r * 0.72 * u.sin() * u.cos()) / denom;
                    if i == 0 { inf.move_to(Point::new(x, y)); } else { inf.line_to(Point::new(x, y)); }
                }
                frame.stroke(&inf.build(), Stroke::default().with_color(theme::accent()).with_width(3.5));
                let u = t * 1.4;
                let denom = 1.0 + u.sin().powi(2);
                let bx = center.x + (r * 0.72 * u.cos()) / denom;
                let by = center.y + (r * 0.72 * u.sin() * u.cos()) / denom;
                frame.fill(&Path::circle(Point::new(bx, by), 9.0 * pulse), theme::with_alpha(theme::yellow(), 0.35));
                frame.fill(&Path::circle(Point::new(bx, by), 5.0), theme::yellow());
            }
            "nomad" => {
                for i in 0..8 {
                    let a = t * 0.4 + (i as f32 / 8.0) * std::f32::consts::TAU;
                    let len = if i % 2 == 0 { r * 0.76 } else { r * 0.46 } * pulse;
                    let mut b = canvas::path::Builder::new();
                    b.move_to(center);
                    b.line_to(Point::new(center.x + a.cos() * len, center.y + a.sin() * len));
                    frame.stroke(
                        &b.build(),
                        Stroke::default()
                            .with_color(if i % 2 == 0 { theme::yellow() } else { theme::blue() })
                            .with_width(if i % 2 == 0 { 3.0 } else { 1.8 }),
                    );
                }
                frame.stroke(&Path::circle(center, r * 0.54), Stroke::default().with_color(theme::accent()).with_width(2.0));
            }
            _ => {
                for (sides, rad, speed, col) in [
                    (6usize, r * 0.74, 0.5f32, theme::blue()),
                    (5usize, r * 0.50, -0.75f32, theme::yellow()),
                ] {
                    let mut b = canvas::path::Builder::new();
                    for i in 0..=sides {
                        let a = t * speed + (i as f32 / sides as f32) * std::f32::consts::TAU;
                        let p = Point::new(center.x + a.cos() * rad * pulse, center.y + a.sin() * rad * pulse);
                        if i == 0 { b.move_to(p); } else { b.line_to(p); }
                    }
                    frame.stroke(&b.build(), Stroke::default().with_color(col).with_width(2.5));
                }
                let orb_a = t * 1.4;
                let op = Point::new(center.x + orb_a.cos() * r * 0.74, center.y + orb_a.sin() * r * 0.74);
                frame.fill(&Path::circle(op, 6.0), theme::accent());
            }
        }

        frame.fill(&Path::circle(center, 6.5 * pulse), theme::accent());
        vec![frame.into_geometry()]
    }
}

// ── Shared UI Primitives (Zero Tofu Glyphs!) ─────────────────────────────────

fn rank_medal_color(rank: usize) -> Color {
    match rank {
        1 => Color::from_rgb(0.98, 0.80, 0.28),
        2 => Color::from_rgb(0.76, 0.78, 0.82),
        3 => Color::from_rgb(0.84, 0.55, 0.28),
        4 => theme::accent(),
        _ => theme::blue(),
    }
}

fn genre_palette_color(idx: usize) -> Color {
    match idx % 6 {
        0 => theme::accent(),
        1 => theme::blue(),
        2 => theme::green(),
        3 => theme::yellow(),
        4 => theme::red(),
        _ => theme::overlay0(),
    }
}

fn glass_card_style(_: &iced::Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(
            theme::surface0(),
            0.52,
        ))),
        border: iced::Border {
            color: theme::surface0(),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

fn stat_card<'a>(
    label: &'a str,
    value: String,
    sub: String,
    accent_color: Color,
) -> Element<'a, Message> {
    container(
        column![
            text(label)
                .size(11)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
            Space::with_height(6),
            text(value)
                .size(25)
                .font(icons::ui_font_bold())
                .color(accent_color),
            Space::with_height(4),
            text(sub)
                .size(12)
                .font(icons::ui_font())
                .color(theme::subtext()),
        ]
        .spacing(0),
    )
    .padding([14, 16])
    .width(Length::FillPortion(1))
    .style(glass_card_style)
    .into()
}

fn gauge_card<'a>(
    label: &'a str,
    center_value: String,
    caption: String,
    fraction: f32,
    color: Color,
    progress: f32,
    tick: u32,
) -> Element<'a, Message> {
    let dial = stack![
        Canvas::new(RadialGaugeCanvas {
            fraction,
            color,
            progress,
            tick,
        })
        .width(Length::Fixed(108.0))
        .height(Length::Fixed(108.0)),
        container(
            text(center_value)
                .size(18)
                .font(icons::ui_font_bold())
                .color(color),
        )
        .width(Length::Fixed(108.0))
        .height(Length::Fixed(108.0))
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    ];

    container(
        column![
            text(label)
                .size(11)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
            Space::with_height(8),
            dial,
            Space::with_height(8),
            text(caption)
                .size(11)
                .font(icons::ui_font())
                .color(theme::subtext())
                .align_x(iced::alignment::Horizontal::Center),
        ]
        .align_x(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([14, 12])
    .width(Length::FillPortion(1))
    .align_x(iced::alignment::Horizontal::Center)
    .style(glass_card_style)
    .into()
}

fn pill_badge<'a>(label: String, color: Color) -> Element<'a, Message> {
    container(
        text(label)
            .size(12)
            .font(icons::ui_font_bold())
            .color(color),
    )
    .padding([5, 11])
    .style(move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(color, 0.14))),
        border: iced::Border {
            color: theme::with_alpha(color, 0.45),
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    })
    .into()
}

fn icon_pill_badge<'a>(icon: &'static str, label: String, color: Color) -> Element<'a, Message> {
    container(
        row![
            text(icon).size(12).font(icons::NERD_FONT_MONO).color(color),
            Space::with_width(6),
            text(label).size(12).font(icons::ui_font_bold()).color(color),
        ]
        .align_y(Alignment::Center),
    )
    .padding([5, 11])
    .style(move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(color, 0.14))),
        border: iced::Border {
            color: theme::with_alpha(color, 0.45),
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    })
    .into()
}

fn primary_icon_button<'a>(
    leading_icon: Option<&'static str>,
    label: String,
    trailing_icon: Option<&'static str>,
    msg: Message,
) -> Element<'a, Message> {
    let mut r = row![].align_y(Alignment::Center);
    if let Some(ic) = leading_icon {
        r = r
            .push(text(ic).size(13).font(icons::NERD_FONT_MONO).color(theme::base()))
            .push(Space::with_width(8));
    }
    r = r.push(
        text(label)
            .size(14)
            .font(icons::ui_font_bold())
            .color(theme::base()),
    );
    if let Some(ic) = trailing_icon {
        r = r
            .push(Space::with_width(8))
            .push(text(ic).size(13).font(icons::NERD_FONT_MONO).color(theme::base()));
    }

    button(r)
        .on_press(msg)
        .padding([10, 20])
        .style(|_, status| {
            let hovered = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if hovered {
                    theme::lerp_color(theme::accent(), theme::text(), 0.15)
                } else {
                    theme::accent()
                })),
                text_color: theme::base(),
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .into()
}

fn secondary_icon_button<'a>(
    leading_icon: Option<&'static str>,
    label: String,
    msg: Message,
) -> Element<'a, Message> {
    let mut r = row![].align_y(Alignment::Center);
    if let Some(ic) = leading_icon {
        r = r
            .push(text(ic).size(13).font(icons::NERD_FONT_MONO))
            .push(Space::with_width(8));
    }
    r = r.push(text(label).size(13).font(icons::ui_font_bold()));

    button(r)
        .on_press(msg)
        .padding([9, 16])
        .style(|_, status| {
            let hovered = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if hovered {
                    theme::with_alpha(theme::accent(), 0.22)
                } else {
                    theme::surface0()
                })),
                text_color: if hovered { theme::accent() } else { theme::text() },
                border: iced::Border {
                    color: if hovered { theme::accent() } else { theme::overlay0() },
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            }
        })
        .into()
}

// ── Main Overlay Entrypoint ──────────────────────────────────────────────────

pub fn view(state: &AppState) -> Element<'_, Message> {
    let wrapped = match &state.show_wrapped {
        Some(w) => w,
        None => return Space::with_width(0).into(),
    };

    let s = &wrapped.snapshot;
    let slide = wrapped.slide_index.min(WRAPPED_SLIDE_COUNT - 1);
    let progress = wrapped.entrance_progress();

    let bass = if matches!(state.playback_state, PlaybackState::Playing) {
        (state.spectrum_bands[..10].iter().sum::<f32>() / 10.0).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut viz_bands_36 = [0.0f32; 36];
    if matches!(state.playback_state, PlaybackState::Playing) {
        for (i, slot) in viz_bands_36.iter_mut().enumerate() {
            let start = i * 4;
            let avg = state.spectrum_bands[start..(start + 4).min(state.spectrum_bands.len())]
                .iter()
                .sum::<f32>()
                / 4.0;
            *slot = avg.clamp(0.0, 1.0);
        }
    }

    let cd_len = wrapped.countdown_len_for_slide(slide);
    let countdown_is_first = cd_len > 0 && wrapped.countdown_step + 1 >= cd_len;

    // 1. Segmented Story Progress Bar (18 clickable chapters)
    let mut seg_row = row![].spacing(4).width(Length::Fill);
    for i in 0..WRAPPED_SLIDE_COUNT {
        let fill_color = if i < slide {
            theme::accent()
        } else if i == slide {
            theme::lerp_color(theme::surface0(), theme::accent(), progress.max(0.45))
        } else {
            theme::with_alpha(theme::overlay0(), 0.35)
        };
        let seg = button(
            container(Space::new(Length::Fill, Length::Fixed(4.0))).style(move |_| {
                iced::widget::container::Style {
                    background: Some(iced::Background::Color(fill_color)),
                    border: iced::Border {
                        radius: 2.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            }),
        )
        .on_press(Message::WrappedGoToSlide(i))
        .padding([4, 0])
        .width(Length::FillPortion(1))
        .style(|_, _| iced::widget::button::Style {
            background: None,
            ..Default::default()
        });
        seg_row = seg_row.push(seg);
    }

    // 2. Top Chrome Bar
    let soundtrack_text = if wrapped.is_showing_drumroll() {
        "Drumroll...".to_string()
    } else if wrapped.soundtrack_enabled {
        if let Some(ref ct) = state.current_track {
            if ct.title.chars().count() > 26 {
                format!("{}...", ct.title.chars().take(24).collect::<String>())
            } else {
                ct.title.clone()
            }
        } else {
            "Soundtrack On".to_string()
        }
    } else {
        "Soundtrack Muted".to_string()
    };

    let soundtrack_btn = button(
        row![
            text(icons::ICON_MUSIC)
                .font(icons::NERD_FONT_MONO)
                .size(13)
                .color(if wrapped.soundtrack_enabled {
                    theme::accent()
                } else {
                    theme::subtext()
                }),
            Space::with_width(8),
            text(soundtrack_text.clone())
                .size(12)
                .font(icons::ui_font_for_bold(&soundtrack_text))
                .shaping(icons::shaping_for(&soundtrack_text))
                .color(if wrapped.soundtrack_enabled {
                    theme::accent()
                } else {
                    theme::subtext()
                }),
        ]
        .align_y(Alignment::Center),
    )
    .on_press(Message::WrappedToggleSoundtrack)
    .padding([6, 12])
    .style(move |_, status| {
        let hovered = matches!(status, iced::widget::button::Status::Hovered);
        iced::widget::button::Style {
            background: Some(iced::Background::Color(if hovered {
                theme::surface0()
            } else {
                theme::with_alpha(theme::surface0(), 0.55)
            })),
            border: iced::Border {
                color: if wrapped.soundtrack_enabled {
                    theme::with_alpha(theme::accent(), 0.55)
                } else {
                    theme::surface0()
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    });

    let close_btn = button(
        text(icons::ICON_TIMES)
            .font(icons::NERD_FONT_MONO)
            .size(16),
    )
    .on_press(Message::CloseWrapped)
    .padding([6, 10])
    .style(|_, status| {
        let hovered = matches!(
            status,
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
        );
        iced::widget::button::Style {
            background: if hovered {
                Some(iced::Background::Color(theme::surface0()))
            } else {
                None
            },
            text_color: if hovered { theme::accent() } else { theme::subtext() },
            border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    });

    let header = row![
        row![
            text(icons::ICON_CROWN)
                .font(icons::NERD_FONT_MONO)
                .size(16)
                .color(theme::accent()),
            Space::with_width(8),
            text(format!("omaTUNES WRAPPED  ·  {}", s.year))
                .size(13)
                .font(icons::ui_font_bold())
                .color(theme::accent()),
        ]
        .align_y(Alignment::Center),
        Space::with_width(Length::Fill),
        soundtrack_btn,
        Space::with_width(8),
        close_btn,
    ]
    .align_y(Alignment::Center);

    // 3. Slide Body — 18 Chapters (Archetype -> Preamble -> Top Songs -> Top Albums -> Top Artists Climax -> Finale!)
    let slide_body: Element<'_, Message> = match slide {
        0 => slide_curtain_drop(wrapped),
        1 => slide_big_numbers(wrapped, progress),
        2 => slide_listening_calendar(wrapped, progress),
        3 => slide_streaks_and_rhythm(wrapped, progress),
        4 => slide_genre_universe(wrapped, progress),
        5 => slide_genre_deep_dive(wrapped),
        6 => slide_musical_age(wrapped, progress),
        7 => slide_time_machine_decades(wrapped, progress),
        8 => slide_deep_cuts_and_habits(wrapped, progress),
        9 => slide_archetype_and_trophies(wrapped, progress, bass),
        10 => slide_top_5_preamble(wrapped, viz_bands_36),
        11 => slide_songs_countdown(wrapped, viz_bands_36),
        12 => slide_top_5_tracks(wrapped, progress),
        13 => slide_albums_countdown(wrapped, progress, viz_bands_36),
        14 => slide_top_albums(wrapped),
        15 => slide_artists_countdown(wrapped, viz_bands_36),
        16 => slide_top_5_artists(wrapped, progress),
        _ => slide_finale_poster(wrapped),
    };

    // 4. Bottom Navigation Bar (Dynamic CTA labels for Countdown & Preamble!)
    let prev_btn: Element<'_, Message> = if slide > 0 || wrapped.countdown_step > 0 {
        secondary_icon_button(
            Some(icons::ICON_ARROW_LEFT),
            "Previous".to_string(),
            Message::WrappedPrevSlide,
        )
    } else {
        Space::with_width(114).into()
    };

    let next_btn: Element<'_, Message> = if wrapped.is_showing_drumroll() {
        primary_icon_button(
            None,
            "Reveal #1".to_string(),
            Some(icons::ICON_ARROW_RIGHT),
            Message::WrappedNextSlide,
        )
    } else if cd_len > 0 && wrapped.countdown_step + 1 < cd_len {
        let next_rank = cd_len - (wrapped.countdown_step + 1);
        primary_icon_button(
            None,
            if next_rank == 1 {
                "Drumroll for #1".to_string()
            } else {
                format!("Reveal #{next_rank}")
            },
            Some(icons::ICON_ARROW_RIGHT),
            Message::WrappedNextSlide,
        )
    } else if slide + 1 < WRAPPED_SLIDE_COUNT {
        let next_label = match slide {
            0 => format!("Unwrap {}", s.year),
            9 => "Enter Top 5s".to_string(),
            10 => "Start Countdown".to_string(),
            11 | 13 | 15 => "Full Top 5".to_string(),
            12 => "Count Down Albums".to_string(),
            14 => "Count Down Artists".to_string(),
            16 => "Final Wrap-Up".to_string(),
            _ => "Next".to_string(),
        };
        primary_icon_button(
            None,
            next_label,
            Some(icons::ICON_ARROW_RIGHT),
            Message::WrappedNextSlide,
        )
    } else {
        primary_icon_button(Some(icons::ICON_CHECK), "Done".to_string(), None, Message::CloseWrapped)
    };

    let footer_hint = row![
        text(format!("{} / {}", slide + 1, WRAPPED_SLIDE_COUNT))
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::subtext()),
        Space::with_width(14),
        text(icons::ICON_ARROW_LEFT)
            .size(11)
            .font(icons::NERD_FONT_MONO)
            .color(theme::overlay0()),
        Space::with_width(4),
        text(icons::ICON_ARROW_RIGHT)
            .size(11)
            .font(icons::NERD_FONT_MONO)
            .color(theme::overlay0()),
        Space::with_width(6),
        text("Navigate   ·   Space Play/Pause   ·   Esc Close")
            .size(11)
            .font(icons::ui_font())
            .color(theme::overlay0()),
    ]
    .align_y(Alignment::Center);

    let footer = row![
        prev_btn,
        Space::with_width(Length::Fill),
        footer_hint,
        Space::with_width(Length::Fill),
        next_btn,
    ]
    .align_y(Alignment::Center);

    let backdrop_canvas = Canvas::new(WrappedBackdropCanvas {
        slide,
        countdown_is_first,
        tick: wrapped.tick,
        bass,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let foreground = container(
        column![
            seg_row,
            Space::with_height(10),
            header,
            Space::with_height(14),
            container(slide_body)
                .width(Length::Fill)
                .height(Length::Fill),
            Space::with_height(14),
            footer,
        ]
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .padding([18, 26])
    .width(Length::Fill)
    .height(Length::Fill);

    let stage_w = (state.window_width - 64.0).clamp(880.0, 1080.0);
    let stage_h = (state.window_height - 64.0).clamp(580.0, 740.0);

    let card = container(
        stack![backdrop_canvas, foreground]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fixed(stage_w))
    .height(Length::Fixed(stage_h))
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::mantle())),
        border: iced::Border {
            color: theme::with_alpha(theme::accent(), 0.55),
            width: 1.5,
            radius: 8.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            offset: [0.0, 10.0].into(),
            blur_radius: 28.0,
        },
        ..Default::default()
    });

    let overlay = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::with_alpha(
                theme::base(),
                0.86,
            ))),
            ..Default::default()
        });

    mouse_area(overlay)
        .interaction(iced::mouse::Interaction::Idle)
        .on_press(Message::Noop)
        .into()
}

// ── 18 Individual Slide Builders ─────────────────────────────────────────────

/// Slide 1/18: Curtain Drop
fn slide_curtain_drop(wrapped: &WrappedState) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let hours = (s.total_minutes / 60.0).round() as u64;

    let hero_cover = container(
        image(wrapped.cover_for(s.top_tracks.get(2).or_else(|| s.top_tracks.first()).map(|t| &t.path)))
            .width(142)
            .height(142)
            .content_fit(iced::ContentFit::Cover),
    )
    .padding(4)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::surface0())),
        border: iced::Border {
            color: theme::accent(),
            width: 1.5,
            radius: 8.0.into(),
        },
        ..Default::default()
    });

    container(
        column![
            hero_cover,
            Space::with_height(18),
            text(format!("JAN 1  –  DEC 31, {}", s.year))
                .size(12)
                .font(icons::ui_font_bold())
                .color(theme::accent()),
            Space::with_height(6),
            text(format!("{}", s.year))
                .size(82)
                .font(icons::ui_font_bold())
                .color(theme::text()),
            text("Your Year in Sound")
                .size(24)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
            Space::with_height(18),
            row![
                pill_badge(format!("{} hours", format_comma_u64(hours)), theme::accent()),
                Space::with_width(8),
                pill_badge(
                    format!("{} plays", format_comma_u64(s.total_plays as u64)),
                    theme::blue(),
                ),
                Space::with_width(8),
                pill_badge(format!("{} artists", s.unique_artists), theme::green()),
                Space::with_width(8),
                pill_badge(format!("{} genres", s.unique_genres), theme::yellow()),
            ]
            .align_y(Alignment::Center),
            Space::with_height(16),
            text("100% local  ·  100% offline  ·  no algorithms, just your music.")
                .size(12)
                .font(icons::ui_font())
                .color(theme::overlay0()),
        ]
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

/// Slide 2/18: Time in Motion
fn slide_big_numbers(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let animated_mins = (s.total_minutes * progress as f64).round() as u64;
    let hours = s.total_minutes / 60.0;
    let full_days = hours / 24.0;
    let avg_mins_per_active = if s.active_days > 0 {
        s.total_minutes / s.active_days as f64
    } else {
        0.0
    };

    let mut top_section = column![
        text("TIME IN MOTION")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(8),
        text(format!("{} minutes", format_comma_u64(animated_mins)))
            .size(58)
            .font(icons::ui_font_bold())
            .color(theme::text()),
        Space::with_height(6),
        text(format!(
            "{:.1} hours  ·  {:.1} non-stop days  ·  avg {} per active day",
            hours,
            full_days,
            format_duration_hm(avg_mins_per_active)
        ))
        .size(16)
        .font(icons::ui_font_bold())
        .color(theme::blue()),
        Space::with_height(8),
        text(fun_time_comparison(s.total_minutes))
            .size(14)
            .font(icons::ui_font())
            .color(theme::subtext()),
    ]
    .align_x(Alignment::Center);

    if let Some(ref yoy) = s.yoy_delta {
        let sign = if yoy.minutes_delta_pct >= 0.0 { "+" } else { "" };
        let color = if yoy.minutes_delta_pct >= 0.0 {
            theme::green()
        } else {
            theme::yellow()
        };
        let extra = if yoy.new_top_artist {
            "  ·  A brand-new #1 Artist took the throne!"
        } else {
            ""
        };
        top_section = top_section.push(Space::with_height(12)).push(pill_badge(
            format!(
                "{sign}{:.0}% listening time vs {}{extra}",
                yoy.minutes_delta_pct, yoy.prev_year
            ),
            color,
        ));
    }

    let grid = row![
        stat_card(
            "TOTAL PLAYS",
            format_comma_u64(s.total_plays as u64),
            format!("{} unique songs", format_comma_u64(s.unique_tracks as u64)),
            theme::accent(),
        ),
        Space::with_width(12),
        stat_card(
            "ARTISTS SPUN",
            format_comma_u64(s.unique_artists as u64),
            "distinct voices in rotation".to_string(),
            theme::blue(),
        ),
        Space::with_width(12),
        stat_card(
            "ALBUMS EXPLORED",
            format_comma_u64(s.unique_albums as u64),
            "records pulled off the shelf".to_string(),
            theme::green(),
        ),
        Space::with_width(12),
        stat_card(
            "GENRES",
            format_comma_u64(s.unique_genres as u64),
            "sonic worlds visited".to_string(),
            theme::yellow(),
        ),
    ]
    .width(Length::Fill);

    container(
        column![top_section, Space::with_height(30), grid]
            .align_x(Alignment::Center)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

/// Slide 3/18: Listening Calendar
fn slide_listening_calendar(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let month_names = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let full_months = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];

    let (peak_idx, peak_mins) = s
        .monthly_minutes
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, &m)| (i, m))
        .unwrap_or((0, 0.0));

    let quietest = s
        .monthly_minutes
        .iter()
        .enumerate()
        .filter(|(_, &m)| m > 0.0)
        .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, &m)| (i, m));

    let mut month_labels = row![].width(Length::Fill).padding([0, 12]);
    for m in month_names {
        month_labels = month_labels.push(
            text(m)
                .size(11)
                .font(icons::ui_font_bold())
                .color(theme::subtext())
                .width(Length::FillPortion(1))
                .align_x(iced::alignment::Horizontal::Center),
        );
    }

    let monthly_card = container(
        column![
            row![
                text("MONTHLY LISTENING WAVE")
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(theme::subtext()),
                Space::with_width(Length::Fill),
                pill_badge(
                    format!("Peak: {} ({})", full_months[peak_idx], format_duration_hm(peak_mins)),
                    theme::accent(),
                ),
            ]
            .align_y(Alignment::Center),
            Space::with_height(10),
            Canvas::new(MonthlyWaveCanvas {
                monthly: s.monthly_minutes,
                progress,
            })
            .width(Length::Fill)
            .height(Length::Fixed(170.0)),
            Space::with_height(6),
            month_labels,
        ]
        .spacing(0),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(glass_card_style);

    let quiet_text = quietest
        .map(|(qi, qm)| format!("Quietest active month: {} ({})", full_months[qi], format_duration_hm(qm)))
        .unwrap_or_else(|| format!("{} active days across {}", s.active_days, s.year));

    let heatmap_card = container(
        column![
            row![
                text(format!("{} CALENDAR PULSE ({} / {} DAYS ACTIVE)", s.year, s.active_days, s.days_in_year))
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(theme::subtext()),
                Space::with_width(Length::Fill),
                text(quiet_text)
                    .size(12)
                    .font(icons::ui_font())
                    .color(theme::subtext()),
            ]
            .align_y(Alignment::Center),
            Space::with_height(10),
            Canvas::new(YearHeatmapCanvas {
                daily_minutes: s.daily_minutes.clone(),
                days_in_year: s.days_in_year,
                progress,
            })
            .width(Length::Fill)
            .height(Length::Fixed(116.0)),
        ]
        .spacing(0),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(glass_card_style);

    column![
        text("YOUR YEAR IN CALENDAR TIME")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(12),
        monthly_card,
        Space::with_height(14),
        heatmap_card,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 4/18: Streaks, Marathons & Weekly Rhythm
fn slide_streaks_and_rhythm(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let day_short = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let day_full = [
        "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
    ];
    let peak_wd = s
        .weekday_minutes
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
        .unwrap_or(0);

    let active_pct = if s.days_in_year > 0 {
        (s.active_days as f32 / s.days_in_year as f32) * 100.0
    } else {
        0.0
    };

    let biggest_sub = s
        .biggest_day_date
        .as_deref()
        .map(|d| format!("{}  ·  {} plays", format_pretty_date(d), s.biggest_day_plays))
        .unwrap_or_else(|| "Top listening day".to_string());

    let marathon_sub = s
        .longest_session_date
        .as_deref()
        .map(format_pretty_date)
        .unwrap_or_else(|| "Unbroken session".to_string());

    let top_cards = row![
        stat_card(
            "LONGEST STREAK",
            format!("{} days", s.longest_streak_days),
            format!("Active {:.0}% of the year", active_pct),
            theme::green(),
        ),
        Space::with_width(14),
        stat_card(
            "BIGGEST SINGLE DAY",
            format_duration_hm(s.biggest_day_minutes),
            biggest_sub,
            theme::yellow(),
        ),
        Space::with_width(14),
        stat_card(
            "LONGEST MARATHON",
            format_duration_hm(s.longest_session_minutes),
            marathon_sub,
            theme::blue(),
        ),
    ]
    .width(Length::Fill);

    let mut wd_labels = row![].width(Length::Fill).padding([0, 14]);
    for d in day_short {
        wd_labels = wd_labels.push(
            text(d)
                .size(12)
                .font(icons::ui_font_bold())
                .color(theme::subtext())
                .width(Length::FillPortion(1))
                .align_x(iced::alignment::Horizontal::Center),
        );
    }

    let weekend_label = if s.habits.weekend_share_pct >= 34.0 {
        format!("Weekend Power Listener ({:.0}% Sat–Sun)", s.habits.weekend_share_pct)
    } else if s.habits.weekend_share_pct <= 22.0 {
        format!("Weekday Flow Specialist ({:.0}% Mon–Fri)", 100.0 - s.habits.weekend_share_pct)
    } else {
        format!("All-Week Rhythm ({:.0}% Sat–Sun)", s.habits.weekend_share_pct)
    };

    let weekday_card = container(
        column![
            row![
                text("WEEKLY CADENCE  (MON – SUN)")
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(theme::subtext()),
                Space::with_width(Length::Fill),
                pill_badge(format!("Peak Day: {}", day_full[peak_wd]), theme::accent()),
                Space::with_width(8),
                pill_badge(weekend_label, theme::green()),
            ]
            .align_y(Alignment::Center),
            Space::with_height(12),
            Canvas::new(WeekdayBarCanvas {
                weekdays: s.weekday_minutes,
                progress,
            })
            .width(Length::Fill)
            .height(Length::Fixed(170.0)),
            Space::with_height(6),
            wd_labels,
        ]
        .spacing(0),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(glass_card_style);

    column![
        text("STREAKS, MARATHONS & WEEKLY RHYTHM")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(14),
        top_cards,
        Space::with_height(16),
        weekday_card,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 5/18: Genre Universe
fn slide_genre_universe(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let gd = &s.genre_deep_dive;
    let shares: Vec<(f32, Color)> = s
        .top_genres
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, g)| (g.share_pct.max(0.5), genre_palette_color(i)))
        .collect();

    let donut = stack![
        Canvas::new(GenreDonutCanvas { shares, progress })
            .width(Length::Fixed(220.0))
            .height(Length::Fixed(220.0)),
        container(
            column![
                text(format!("{}", s.unique_genres))
                    .size(34)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
                text("genres")
                    .size(12)
                    .font(icons::ui_font())
                    .color(theme::subtext()),
            ]
            .align_x(Alignment::Center),
        )
        .width(Length::Fixed(220.0))
        .height(Length::Fixed(220.0))
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    ];

    let left_card = container(
        column![
            pill_badge(format!("DIVERSITY SCORE  ·  {} / 100", gd.diversity_score), theme::accent()),
            Space::with_height(16),
            donut,
            Space::with_height(16),
            text(&gd.diversity_label)
                .size(20)
                .font(icons::ui_font_bold())
                .color(theme::text()),
            Space::with_height(6),
            text(format!(
                "#1 Genre: {} ({:.1}%)",
                gd.top_genre_name,
                s.top_genres.first().map(|g| g.share_pct).unwrap_or(0.0)
            ))
            .size(13)
            .font(icons::ui_font_bold())
            .color(theme::blue()),
        ]
        .align_x(Alignment::Center),
    )
    .padding(22)
    .width(Length::FillPortion(5))
    .height(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Center)
    .style(glass_card_style);

    let mut legend = column![
        text("TOP GENRES BREAKDOWN")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(14),
    ]
    .spacing(0);

    let max_share = s.top_genres.first().map(|g| g.share_pct).unwrap_or(1.0).max(1.0);
    for (i, g) in s.top_genres.iter().take(6).enumerate() {
        let col = genre_palette_color(i);
        let bar_w = ((g.share_pct / max_share) * progress * 290.0).clamp(14.0, 290.0);
        let row_card = container(
            column![
                row![
                    text(format!("#{}", i + 1))
                        .size(14)
                        .font(icons::ui_font_bold())
                        .color(col)
                        .width(Length::Fixed(28.0)),
                    text(&g.name)
                        .size(15)
                        .font(icons::ui_font_for_bold(&g.name))
                        .shaping(icons::shaping_for(&g.name))
                        .color(theme::text())
                        .width(Length::Fill),
                    text(format!("{:.1}%  ·  {}", g.share_pct, format_duration_hm(g.minutes)))
                        .size(12)
                        .font(icons::ui_font_bold())
                        .color(theme::subtext()),
                ]
                .align_y(Alignment::Center),
                Space::with_height(6),
                container(Space::new(Length::Fixed(bar_w), Length::Fixed(7.0))).style(
                    move |_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(col)),
                        border: iced::Border {
                            radius: 4.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ),
            ]
            .spacing(0),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::mantle())),
            border: iced::Border {
                color: theme::surface0(),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });
        legend = legend.push(row_card).push(Space::with_height(8));
    }

    let right_card = container(legend)
        .padding(20)
        .width(Length::FillPortion(6))
        .height(Length::Fill)
        .style(glass_card_style);

    column![
        text("YOUR GENRE UNIVERSE")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(12),
        row![left_card, Space::with_width(16), right_card]
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 6/18: Genre Deep Dive & Sonic Palette
fn slide_genre_deep_dive(wrapped: &WrappedState) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let gd = &s.genre_deep_dive;

    let vibe_card = container(
        column![
            icon_pill_badge(icons::ICON_WAND, "YOUR SONIC PALETTE".to_string(), theme::accent()),
            Space::with_height(14),
            text(&gd.sonic_vibe_title)
                .size(30)
                .font(icons::ui_font_bold())
                .color(theme::text()),
            Space::with_height(8),
            text(&gd.sonic_vibe_desc)
                .size(14)
                .font(icons::ui_font())
                .color(theme::subtext()),
            Space::with_height(18),
            row![
                container(
                    column![
                        text(format!("{} CHAMPION ARTIST", gd.top_genre_name.to_uppercase()))
                            .size(10)
                            .font(icons::ui_font_bold())
                            .color(theme::yellow()),
                        Space::with_height(4),
                        text(gd.top_genre_top_artist.as_deref().unwrap_or("—"))
                            .size(17)
                            .font(icons::ui_font_for_bold(
                                gd.top_genre_top_artist.as_deref().unwrap_or("")
                            ))
                            .shaping(icons::shaping_for(
                                gd.top_genre_top_artist.as_deref().unwrap_or("")
                            ))
                            .color(theme::text()),
                    ]
                    .spacing(0),
                )
                .padding([12, 14])
                .width(Length::FillPortion(1))
                .style(|_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::mantle())),
                    border: iced::Border {
                        color: theme::surface0(),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }),
                Space::with_width(12),
                container(
                    column![
                        text(format!("{} ANTHEM TRACK", gd.top_genre_name.to_uppercase()))
                            .size(10)
                            .font(icons::ui_font_bold())
                            .color(theme::blue()),
                        Space::with_height(4),
                        text(gd.top_genre_top_track.as_deref().unwrap_or("—"))
                            .size(17)
                            .font(icons::ui_font_for_bold(
                                gd.top_genre_top_track.as_deref().unwrap_or("")
                            ))
                            .shaping(icons::shaping_for(
                                gd.top_genre_top_track.as_deref().unwrap_or("")
                            ))
                            .color(theme::text()),
                    ]
                    .spacing(0),
                )
                .padding([12, 14])
                .width(Length::FillPortion(1))
                .style(|_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::mantle())),
                    border: iced::Border {
                        color: theme::surface0(),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }),
            ]
            .width(Length::Fill),
        ]
        .spacing(0),
    )
    .padding(20)
    .width(Length::Fill)
    .style(glass_card_style);

    let niche_card = {
        let (niche_name, niche_sub) = match &gd.niche_genre {
            Some((name, plays)) => (
                name.clone(),
                format!("A rare detour — spun {plays} times in {}", s.year),
            ),
            None => (
                "Pure Focus".to_string(),
                "You stayed fiercely loyal to your core genres".to_string(),
            ),
        };
        stat_card("HIDDEN GEM GENRE", niche_name, niche_sub, theme::green())
    };

    let crossover_card = stat_card(
        "GENRE-BENDING TRACKS",
        format_comma_u64(gd.crossover_tracks_count as u64),
        "multi-genre crossover songs played".to_string(),
        theme::yellow(),
    );

    let mut sub_row = row![].spacing(8);
    if gd.sub_genres.is_empty() {
        sub_row = sub_row.push(
            text("Keep tagging sub-genres to expand your spectrum cloud.")
                .size(12)
                .font(icons::ui_font())
                .color(theme::subtext()),
        );
    } else {
        for (i, sg) in gd.sub_genres.iter().take(6).enumerate() {
            sub_row = sub_row.push(pill_badge(sg.clone(), genre_palette_color(i + 1)));
        }
    }

    let spectrum_card = container(
        column![
            text("EXTENDED SUB-GENRE SPECTRUM (#6 – #11)")
                .size(11)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
            Space::with_height(10),
            sub_row,
        ]
        .spacing(0),
    )
    .padding([14, 18])
    .width(Length::Fill)
    .style(glass_card_style);

    column![
        text("GENRE DEEP DIVE & STYLE PROFILE")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(12),
        vibe_card,
        Space::with_height(14),
        row![niche_card, Space::with_width(14), crossover_card].width(Length::Fill),
        Space::with_height(14),
        spectrum_card,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 7/18: Your Musical Age (Full 360° Animated Vintage Clock!)
fn slide_musical_age(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let Some(ref ma) = s.musical_age else {
        return container(
            column![
                text("YOUR MUSICAL AGE")
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::accent()),
                Space::with_height(14),
                text("Timeless")
                    .size(48)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
                Space::with_height(8),
                text("Tag release years in your library to unlock your Musical Age Clock.")
                    .size(14)
                    .font(icons::ui_font())
                    .color(theme::subtext()),
            ]
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into();
    };

    let animated_age = ((ma.musical_age as f32) * progress).round().max(1.0) as u32;

    let clock_card = container(
        column![
            text("ERA CHRONOMETER")
                .size(11)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
            Space::with_height(12),
            Canvas::new(MusicalAgeClockCanvas {
                era_year: ma.dominant_era_year,
                wrapped_year: s.year,
                progress,
                tick: wrapped.tick,
            })
            .width(Length::Fixed(230.0))
            .height(Length::Fixed(230.0)),
            Space::with_height(14),
            text(format!("Peak Era: {}", ma.dominant_era_year))
                .size(18)
                .font(icons::ui_font_bold())
                .color(theme::yellow()),
            Space::with_height(8),
            pill_badge(
                format!("Golden 5-Year Window: {} – {}", ma.window_start_year, ma.window_end_year),
                theme::blue(),
            ),
        ]
        .align_x(Alignment::Center),
    )
    .padding(22)
    .width(Length::FillPortion(5))
    .height(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Center)
    .style(glass_card_style);

    let age_card = container(
        column![
            pill_badge("REMINISCENCE BUMP ANALYSIS".to_string(), theme::accent()),
            Space::with_height(14),
            text("Your Musical Age is")
                .size(18)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
            text(format!("{animated_age}"))
                .size(92)
                .font(icons::ui_font_bold())
                .color(theme::yellow()),
            Space::with_height(4),
            text(&ma.era_persona)
                .size(24)
                .font(icons::ui_font_bold())
                .color(theme::text()),
            Space::with_height(10),
            text(&ma.era_blurb)
                .size(14)
                .font(icons::ui_font())
                .color(theme::subtext()),
            Space::with_height(18),
            row![
                pill_badge(
                    format!("Catalog Span: {} years", ma.history_span_years),
                    theme::green(),
                ),
                Space::with_width(8),
                pill_badge(
                    format!("Avg Year: {}", s.avg_release_year.unwrap_or(ma.dominant_era_year)),
                    theme::accent(),
                ),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(0)
        .width(Length::Fill),
    )
    .padding([24, 28])
    .width(Length::FillPortion(6))
    .height(Length::Fill)
    .align_y(iced::alignment::Vertical::Center)
    .style(glass_card_style);

    column![
        text("MUSICAL TIME MACHINE  ·  PART 1")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(12),
        row![clock_card, Space::with_width(16), age_card]
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 8/18: Musical Time Machine Part 2 (Decade Skyline + Q1–Q4 Album Art!)
fn slide_time_machine_decades(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;

    let mut top_decades = s.decade_breakdown.clone();
    top_decades.sort_by(|a, b| b.1.cmp(&a.1));
    top_decades.truncate(8);
    top_decades.sort_by_key(|(dec, _)| *dec);

    let peak_dec = top_decades
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(d, c)| format!("{d}s ({c} plays)"))
        .unwrap_or_else(|| "Multi-Era".to_string());

    let mut dec_labels = row![].width(Length::Fill).padding([0, 14]);
    for (dec, count) in &top_decades {
        dec_labels = dec_labels.push(
            column![
                text(format!("{dec}s"))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
                text(format!("{count}"))
                    .size(10)
                    .font(icons::ui_font())
                    .color(theme::subtext()),
            ]
            .align_x(Alignment::Center)
            .width(Length::FillPortion(1)),
        );
    }

    let skyline_card = container(
        column![
            row![
                text("DECADE SKYLINE  (YOUR SOUND ACROSS THE YEARS)")
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(theme::subtext()),
                Space::with_width(Length::Fill),
                pill_badge(format!("Peak Decade: {peak_dec}"), theme::yellow()),
            ]
            .align_y(Alignment::Center),
            Space::with_height(8),
            Canvas::new(DecadeSkylineCanvas {
                decades: top_decades,
                progress,
                tick: wrapped.tick,
            })
            .width(Length::Fill)
            .height(Length::Fixed(158.0)),
            Space::with_height(4),
            dec_labels,
        ]
        .spacing(0),
    )
    .padding([14, 18])
    .width(Length::Fill)
    .style(glass_card_style);

    let oldest_card = container(
        column![
            text(
                s.oldest_track
                    .as_ref()
                    .map(|(_, _, y)| format!("DEEPEST THROWBACK  ({y})"))
                    .unwrap_or_else(|| "DEEPEST THROWBACK".to_string())
            )
            .size(10)
            .font(icons::ui_font_bold())
            .color(theme::yellow()),
            Space::with_height(4),
            text(
                s.oldest_track
                    .as_ref()
                    .map(|(t, a, _)| format!("{t} — {a}"))
                    .unwrap_or_else(|| "No release year tags".to_string())
            )
            .size(14)
            .font(icons::ui_font_for_bold(
                s.oldest_track.as_ref().map(|(t, _, _)| t.as_str()).unwrap_or("")
            ))
            .shaping(icons::shaping_for(
                s.oldest_track.as_ref().map(|(t, _, _)| t.as_str()).unwrap_or("")
            ))
            .color(theme::text()),
        ]
        .spacing(0),
    )
    .padding([12, 16])
    .width(Length::FillPortion(1))
    .style(glass_card_style);

    let newest_card = container(
        column![
            text(
                s.newest_track
                    .as_ref()
                    .map(|(_, _, y)| format!("FRESHEST SPIN  ({y})"))
                    .unwrap_or_else(|| "FRESHEST SPIN".to_string())
            )
            .size(10)
            .font(icons::ui_font_bold())
            .color(theme::green()),
            Space::with_height(4),
            text(
                s.newest_track
                    .as_ref()
                    .map(|(t, a, _)| format!("{t} — {a}"))
                    .unwrap_or_else(|| "No release year tags".to_string())
            )
            .size(14)
            .font(icons::ui_font_for_bold(
                s.newest_track.as_ref().map(|(t, _, _)| t.as_str()).unwrap_or("")
            ))
            .shaping(icons::shaping_for(
                s.newest_track.as_ref().map(|(t, _, _)| t.as_str()).unwrap_or("")
            ))
            .color(theme::text()),
        ]
        .spacing(0),
    )
    .padding([12, 16])
    .width(Length::FillPortion(1))
    .style(glass_card_style);

    let mut body = column![
        text("MUSICAL TIME MACHINE  ·  PART 2")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(10),
        skyline_card,
        Space::with_height(12),
        row![oldest_card, Space::with_width(14), newest_card].width(Length::Fill),
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill);

    if !s.seasonal_top.is_empty() {
        let mut season_row = row![].spacing(10).width(Length::Fill);
        for (idx, sea) in s.seasonal_top.iter().take(4).enumerate() {
            let accent_col = genre_palette_color(idx);
            let thumb = container(
                image(wrapped.cover_for(sea.sample_track_path.as_ref()))
                    .width(48)
                    .height(48)
                    .content_fit(iced::ContentFit::Cover),
            )
            .padding(2)
            .style(move |_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    color: theme::with_alpha(accent_col, 0.7),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });

            let card_inner = row![
                thumb,
                Space::with_width(10),
                column![
                    text(&sea.season_name)
                        .size(10)
                        .font(icons::ui_font_bold())
                        .color(accent_col),
                    Space::with_height(2),
                    text(&sea.top_artist)
                        .size(13)
                        .font(icons::ui_font_for_bold(&sea.top_artist))
                        .shaping(icons::shaping_for(&sea.top_artist))
                        .color(theme::text()),
                    text(&sea.top_genre)
                        .size(11)
                        .font(icons::ui_font())
                        .color(theme::subtext()),
                ]
                .spacing(1)
                .width(Length::Fill),
            ]
            .align_y(Alignment::Center);

            let el: Element<'_, Message> = if let Some(ref p) = sea.sample_track_path {
                button(card_inner)
                    .on_press(Message::WrappedPlayTrack(p.clone()))
                    .padding([10, 10])
                    .width(Length::FillPortion(1))
                    .style(|_, status| {
                        let hovered = matches!(status, iced::widget::button::Status::Hovered);
                        iced::widget::button::Style {
                            background: Some(iced::Background::Color(if hovered {
                                theme::surface0()
                            } else {
                                theme::with_alpha(theme::surface0(), 0.52)
                            })),
                            border: iced::Border {
                                color: if hovered { theme::accent() } else { theme::surface0() },
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                    .into()
            } else {
                container(card_inner)
                    .padding([10, 10])
                    .width(Length::FillPortion(1))
                    .style(glass_card_style)
                    .into()
            };

            season_row = season_row.push(el);
        }
        body = body.push(Space::with_height(12)).push(season_row);
    }

    body.into()
}

/// Slide 9/18: Deep Cuts, Loyalty & Habits (4 Radial Gauges + Crystal-Clear Rotation Split Bar)
fn slide_deep_cuts_and_habits(
    wrapped: &WrappedState,
    progress: f32,
) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let h = &s.habits;

    let avg_len_m = h.avg_track_length_secs / 60;
    let avg_len_s = h.avg_track_length_secs % 60;
    let length_vibe = if h.avg_track_length_secs >= 300 {
        "Epic prog & extended-cut enjoyer"
    } else if h.avg_track_length_secs <= 195 {
        "Short, punchy, zero-filler tracks"
    } else {
        "Sweet-spot classic song runtime"
    };

    let repeat_avg = if s.unique_tracks > 0 {
        s.total_plays as f32 / s.unique_tracks as f32
    } else {
        0.0
    };

    let gauges = row![
        gauge_card(
            "LIBRARY COVERAGE",
            format!("{:.1}%", h.library_coverage_pct),
            format!(
                "{} / {} tracks",
                format_comma_u64(s.unique_tracks as u64),
                format_comma_u64(h.library_total_tracks.max(s.unique_tracks) as u64)
            ),
            (h.library_coverage_pct / 100.0).max(0.05),
            theme::accent(),
            progress,
            wrapped.tick,
        ),
        Space::with_width(12),
        gauge_card(
            "OBSESSION FACTOR",
            format!("{:.1}x", h.obsession_multiplier),
            "#1 track vs avg song".to_string(),
            (h.obsession_multiplier / 20.0).clamp(0.08, 1.0),
            theme::yellow(),
            progress,
            wrapped.tick,
        ),
        Space::with_width(12),
        gauge_card(
            "REPLAY DEPTH",
            format!("{:.1}x", repeat_avg),
            "avg spins per track".to_string(),
            (repeat_avg / 15.0).clamp(0.08, 1.0),
            theme::green(),
            progress,
            wrapped.tick,
        ),
        Space::with_width(12),
        gauge_card(
            "ALBUM COMMITMENT",
            format!("{:.1}", h.album_commitment_avg),
            "tracks / top album".to_string(),
            (h.album_commitment_avg / 12.0).clamp(0.08, 1.0),
            theme::blue(),
            progress,
            wrapped.tick,
        ),
    ]
    .width(Length::Fill);

    let plays_per_day = if s.active_days > 0 {
        s.total_plays as f64 / s.active_days as f64
    } else {
        0.0
    };
    let mid_cards = row![
        stat_card(
            "ONE-HIT WONDERS",
            format_comma_u64(h.one_hit_wonders as u64),
            "tracks played once all year".to_string(),
            theme::blue(),
        ),
        Space::with_width(12),
        stat_card(
            "AVERAGE SONG LENGTH",
            format!("{avg_len_m}:{avg_len_s:02}"),
            length_vibe.to_string(),
            theme::green(),
        ),
        Space::with_width(12),
        stat_card(
            "DAILY VELOCITY",
            format!("{:.1} plays", plays_per_day),
            "average per active day".to_string(),
            theme::accent(),
        ),
    ]
    .width(Length::Fill);

    let dot = |col: Color| {
        container(Space::new(Length::Fixed(10.0), Length::Fixed(10.0))).style(move |_| {
            iced::widget::container::Style {
                background: Some(iced::Background::Color(col)),
                border: iced::Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
    };

    let rotation_card = container(
        column![
            row![
                text("HEAVY ROTATION vs. DEEP CUTS")
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(theme::subtext()),
                Space::with_width(Length::Fill),
                text(format!(
                    "How your listening time split across {} artists in {}",
                    s.unique_artists, s.year
                ))
                .size(12)
                .font(icons::ui_font())
                .color(theme::subtext()),
            ]
            .align_y(Alignment::Center),
            Space::with_height(10),
            Canvas::new(RotationSplitCanvas {
                top5_pct: h.top5_artists_pct,
                mid_pct: h.mid_artists_pct,
                deep_pct: h.deep_cuts_pct,
                progress,
            })
            .width(Length::Fill)
            .height(Length::Fixed(22.0)),
            Space::with_height(10),
            row![
                dot(theme::accent()),
                Space::with_width(6),
                text(format!("Top 5 Artists: {:.0}%", h.top5_artists_pct))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
                Space::with_width(22),
                dot(theme::blue()),
                Space::with_width(6),
                text(format!("Regular Rotation (#6–#15): {:.0}%", h.mid_artists_pct))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
                Space::with_width(22),
                dot(theme::green()),
                Space::with_width(6),
                text(format!("Deep Cuts (#16+): {:.0}%", h.deep_cuts_pct))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(0),
    )
    .padding([14, 18])
    .width(Length::Fill)
    .style(glass_card_style);

    column![
        text("DEEP CUTS, LOYALTY & HABITS")
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(12),
        gauges,
        Space::with_height(14),
        mid_cards,
        Space::with_height(14),
        rotation_card,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 10/18: SPOTIFY-STYLE PREAMBLE HYPE SLIDE ("Now Let's Check Out Your Top 5s!")
fn slide_top_5_preamble(wrapped: &WrappedState, viz_bands: [f32; 36]) -> Element<'_, Message> {
    let s = &wrapped.snapshot;

    let roadmap = row![
        container(
            row![
                text(icons::ICON_MUSIC)
                    .font(icons::NERD_FONT_MONO)
                    .size(16)
                    .color(theme::accent()),
                Space::with_width(10),
                column![
                    text("FIRST UP")
                        .size(10)
                        .font(icons::ui_font_bold())
                        .color(theme::accent()),
                    text("Top 5 Songs")
                        .size(15)
                        .font(icons::ui_font_bold())
                        .color(theme::text()),
                ]
                .spacing(2),
            ]
            .align_y(Alignment::Center),
        )
        .padding([12, 18])
        .width(Length::FillPortion(1))
        .style(glass_card_style),
        Space::with_width(12),
        container(
            row![
                text(icons::ICON_CD)
                    .font(icons::NERD_FONT_MONO)
                    .size(16)
                    .color(theme::blue()),
                Space::with_width(10),
                column![
                    text("NEXT UP")
                        .size(10)
                        .font(icons::ui_font_bold())
                        .color(theme::blue()),
                    text("Top 5 Albums")
                        .size(15)
                        .font(icons::ui_font_bold())
                        .color(theme::text()),
                ]
                .spacing(2),
            ]
            .align_y(Alignment::Center),
        )
        .padding([12, 18])
        .width(Length::FillPortion(1))
        .style(glass_card_style),
        Space::with_width(12),
        container(
            row![
                text(icons::ICON_PERSON)
                    .font(icons::NERD_FONT_MONO)
                    .size(16)
                    .color(theme::yellow()),
                Space::with_width(10),
                column![
                    text("THE FINALE")
                        .size(10)
                        .font(icons::ui_font_bold())
                        .color(theme::yellow()),
                    text("Top 5 Artists")
                        .size(15)
                        .font(icons::ui_font_bold())
                        .color(theme::text()),
                ]
                .spacing(2),
            ]
            .align_y(Alignment::Center),
        )
        .padding([12, 18])
        .width(Length::FillPortion(1))
        .style(glass_card_style),
    ]
    .width(Length::Fixed(640.0));

    container(
        column![
            icon_pill_badge(
                icons::ICON_FIRE,
                "THE MAIN EVENT".to_string(),
                theme::yellow(),
            ),
            Space::with_height(18),
            text("Now let's check out")
                .size(28)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
            text("Your Top 5s.")
                .size(62)
                .font(icons::ui_font_bold())
                .color(theme::text()),
            Space::with_height(12),
            text(format!(
                "One year. {} plays. Counting down from #5 to #1 — with every track playing live.",
                format_comma_u64(s.total_plays as u64)
            ))
            .size(15)
            .font(icons::ui_font())
            .color(theme::subtext()),
            Space::with_height(24),
            roadmap,
            Space::with_height(22),
            container(
                Canvas::new(CountdownVisualizerCanvas {
                    bands: viz_bands,
                    accent_color: theme::accent(),
                    tick: wrapped.tick,
                })
                .width(Length::Fixed(520.0))
                .height(Length::Fixed(54.0)),
            ),
        ]
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

/// Helper: Interactive clickable `#5 · #4 · #3 · #2 · #1` rank pill bar
fn countdown_rank_strip<'a>(
    category_label: &'a str,
    total: usize,
    current_step: usize,
) -> Element<'a, Message> {
    let mut pills = row![
        text(category_label)
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_width(Length::Fill),
    ]
    .align_y(Alignment::Center)
    .spacing(6);

    for step in 0..total {
        let rank = total - step;
        let is_current = step == current_step;
        let is_revealed = step <= current_step;
        let medal = rank_medal_color(rank);
        let pill = button(
            text(format!("#{rank}"))
                .size(12)
                .font(icons::ui_font_bold())
                .color(if is_current {
                    theme::base()
                } else if is_revealed {
                    medal
                } else {
                    theme::overlay0()
                }),
        )
        .on_press(Message::WrappedSetCountdownStep(step))
        .padding([4, 12])
        .style(move |_, status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if is_current {
                    medal
                } else if hovered {
                    theme::surface0()
                } else {
                    theme::with_alpha(theme::surface0(), 0.45)
                })),
                border: iced::Border {
                    color: if is_current || is_revealed {
                        medal
                    } else {
                        theme::surface0()
                    },
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }
        });
        pills = pills.push(pill);
    }

    pills.width(Length::Fill).into()
}

/// Helper: Click-to-Proceed "#1 Drumroll Splash" before unveiling #1 Song / Album / Artist
fn number_one_drumroll_splash<'a>(
    wrapped: &'a WrappedState,
    category_label: &'a str,
    headline: String,
    reveal_cta: String,
    total: usize,
    step: usize,
) -> Element<'a, Message> {
    let gold = Color::from_rgb(0.98, 0.80, 0.28);
    let drumroll = stack![
        Canvas::new(DrumrollHaloCanvas { tick: wrapped.tick })
            .width(Length::Fill)
            .height(Length::Fill),
        container(
            column![
                icon_pill_badge(icons::ICON_CROWN, "DRUMROLL PLEASE".to_string(), gold),
                Space::with_height(12),
                text("#1")
                    .size(116)
                    .font(icons::ui_font_bold())
                    .color(gold),
                Space::with_height(8),
                text(headline)
                    .size(26)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
                Space::with_height(18),
                primary_icon_button(
                    Some(icons::ICON_CROWN),
                    reveal_cta,
                    Some(icons::ICON_ARROW_RIGHT),
                    Message::WrappedNextSlide,
                ),
                Space::with_height(10),
                text("Click anywhere or press  →  to unveil")
                    .size(12)
                    .font(icons::ui_font())
                    .color(theme::subtext()),
            ]
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    ];

    let stage = mouse_area(
        container(drumroll)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(glass_card_style),
    )
    .on_press(Message::WrappedNextSlide);

    column![
        countdown_rank_strip(category_label, total, step),
        Space::with_height(12),
        stage,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Helper: Unmistakable Giant Rank Column (`#5` / `#4` / `#3` / `#2` / `#1` + ordinal label)
fn big_rank_badge<'a>(rank: usize, medal: Color) -> Element<'a, Message> {
    let ordinal = match rank {
        1 => "NUMBER ONE",
        2 => "2ND PLACE",
        3 => "3RD PLACE",
        4 => "4TH PLACE",
        _ => "5TH PLACE",
    };

    container(
        column![
            text(format!("#{rank}"))
                .size(64)
                .font(icons::ui_font_bold())
                .color(medal),
            text(ordinal)
                .size(11)
                .font(icons::ui_font_bold())
                .color(theme::subtext()),
        ]
        .align_x(Alignment::Center),
    )
    .width(Length::Fixed(116.0))
    .height(Length::Fixed(210.0))
    .center_x(Length::Fixed(116.0))
    .center_y(Length::Fixed(210.0))
    .style(move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(medal, 0.12))),
        border: iced::Border {
            color: theme::with_alpha(medal, 0.55),
            width: if rank == 1 { 2.0 } else { 1.5 },
            radius: 8.0.into(),
        },
        ..Default::default()
    })
    .into()
}

/// Helper: Renders an Artist's multi-album discography collage (2x2 / 3-tile / 2-tile / 1-tile)
fn artist_collage_widget<'a>(
    wrapped: &'a WrappedState,
    artist: &'a crate::wrapped::WrappedArtist,
    total_size: f32,
    medal: Color,
    is_crown: bool,
) -> Element<'a, Message> {
    let mut paths: Vec<&PathBuf> = artist.album_cover_paths.iter().take(4).collect();
    if paths.is_empty() {
        if let Some(ref p) = artist.top_track_path {
            paths.push(p);
        }
    }

    let gap = if total_size >= 140.0 { 4.0 } else { 2.0 };
    let inner_size = (total_size - 8.0).max(24.0);
    let half = ((inner_size - gap) * 0.5).max(10.0);

    let tile = |p: Option<&PathBuf>, w: f32, h: f32| {
        image(wrapped.cover_for(p))
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .content_fit(iced::ContentFit::Cover)
    };

    let collage_content: Element<'a, Message> = match paths.len() {
        0 => tile(None, inner_size, inner_size).into(),
        1 => tile(Some(paths[0]), inner_size, inner_size).into(),
        2 => row![
            tile(Some(paths[0]), half, inner_size),
            Space::with_width(Length::Fixed(gap)),
            tile(Some(paths[1]), half, inner_size),
        ]
        .into(),
        3 => row![
            tile(Some(paths[0]), half, inner_size),
            Space::with_width(Length::Fixed(gap)),
            column![
                tile(Some(paths[1]), half, half),
                Space::with_height(Length::Fixed(gap)),
                tile(Some(paths[2]), half, half),
            ],
        ]
        .into(),
        _ => column![
            row![
                tile(Some(paths[0]), half, half),
                Space::with_width(Length::Fixed(gap)),
                tile(Some(paths[1]), half, half),
            ],
            Space::with_height(Length::Fixed(gap)),
            row![
                tile(Some(paths[2]), half, half),
                Space::with_width(Length::Fixed(gap)),
                tile(Some(paths[3]), half, half),
            ],
        ]
        .into(),
    };

    container(collage_content)
        .padding(if total_size >= 140.0 { 4 } else { 2 })
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::mantle())),
            border: iced::Border {
                color: medal,
                width: if is_crown { 2.5 } else { 1.5 },
                radius: if total_size >= 140.0 { 8.0 } else { 5.0 }.into(),
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.42),
                offset: [0.0, 5.0].into(),
                blur_radius: if total_size >= 140.0 { 16.0 } else { 6.0 },
            },
            ..Default::default()
        })
        .into()
}

/// Slide 12/18: TOP 5 SONGS COUNTDOWN (#5 -> #4 -> #3 -> #2 -> #1 with Spinning Circular Vinyl Single!)
fn slide_songs_countdown(wrapped: &WrappedState, viz_bands: [f32; 36]) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let total = s.top_tracks.len().min(5);
    if total == 0 {
        return container(text("No track plays recorded").color(theme::overlay0()))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }

    let step = wrapped.countdown_step.min(total - 1);
    let item_idx = total - 1 - step;
    let rank = item_idx + 1;

    // Click-to-Proceed "#1 Drumroll Splash"
    if rank == 1 && wrapped.is_showing_drumroll() {
        return number_one_drumroll_splash(
            wrapped,
            "TOP 5 SONGS COUNTDOWN",
            format!("And your #1 Song of {} is...", s.year),
            format!("Reveal #1 Song of {}", s.year),
            total,
            step,
        );
    }

    let tr = &s.top_tracks[item_idx];
    let medal = rank_medal_color(rank);

    let suspense_copy = match rank {
        5 => "The track that kept pulling you back.",
        4 => "Always one click away in your queue.",
        3 => "Heavy rotation royalty all year long.",
        2 => "So close to the crown — an unforgettable runner-up.",
        _ => "Your undisputed soundtrack of the year.",
    };

    // Visually Distinct Song Art: Slowly Spinning Circular Vinyl Single Disc!
    let spin_angle = iced::Radians(wrapped.tick as f32 * 0.011);
    let spinning_vinyl = stack![
        Canvas::new(VinylDiscFrameCanvas {
            medal,
            tick: wrapped.tick,
        })
        .width(Length::Fixed(222.0))
        .height(Length::Fixed(222.0)),
        container(
            image(wrapped.circular_cover_for(Some(&tr.path)))
                .width(188)
                .height(188)
                .content_fit(iced::ContentFit::Cover)
                .rotation(iced::Rotation::Floating(spin_angle)),
        )
        .width(Length::Fixed(222.0))
        .height(Length::Fixed(222.0))
        .center_x(Length::Fixed(222.0))
        .center_y(Length::Fixed(222.0)),
    ];

    let details = column![
        icon_pill_badge(
            if rank == 1 { icons::ICON_CROWN } else { icons::ICON_MUSIC },
            format!("#{rank} SONG OF {}", s.year),
            medal,
        ),
        Space::with_height(10),
        text(suspense_copy)
            .size(13)
            .font(icons::ui_font())
            .color(theme::subtext()),
        Space::with_height(8),
        text(&tr.title)
            .size(if rank == 1 { 32 } else { 28 })
            .font(icons::ui_font_for_bold(&tr.title))
            .shaping(icons::shaping_for(&tr.title))
            .color(theme::text()),
        Space::with_height(4),
        text(format!("{}  ·  {}", tr.artist, tr.album))
            .size(15)
            .font(icons::ui_font_for(&tr.artist))
            .shaping(icons::shaping_for(&tr.artist))
            .color(theme::subtext()),
        Space::with_height(14),
        row![
            pill_badge(format!("{} plays", tr.play_count), medal),
            Space::with_width(8),
            pill_badge(
                format!("~{} listened", format_duration_hm(tr.estimated_minutes)),
                theme::blue(),
            ),
        ]
        .align_y(Alignment::Center),
        Space::with_height(12),
        row![
            text(icons::ICON_MUSIC)
                .font(icons::NERD_FONT_MONO)
                .size(12)
                .color(theme::green()),
            Space::with_width(6),
            text(format!("Now playing: {}", tr.title))
                .size(12)
                .font(icons::ui_font_for_bold(&tr.title))
                .shaping(icons::shaping_for(&tr.title))
                .color(theme::green()),
        ]
        .align_y(Alignment::Center),
    ]
    .width(Length::Fill);

    let main_card = container(
        row![
            big_rank_badge(rank, medal),
            Space::with_width(16),
            spinning_vinyl,
            Space::with_width(22),
            details,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([18, 22])
    .width(Length::Fill)
    .style(glass_card_style);

    let viz_card = container(
        Canvas::new(CountdownVisualizerCanvas {
            bands: viz_bands,
            accent_color: medal,
            tick: wrapped.tick,
        })
        .width(Length::Fill)
        .height(Length::Fixed(82.0)),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .style(glass_card_style);

    column![
        countdown_rank_strip("TOP 5 SONGS COUNTDOWN", total, step),
        Space::with_height(14),
        main_card,
        Space::with_height(14),
        viz_card,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 13/18: Top 5 Songs Recap Board (Circular Vinyl Singles!)
fn slide_top_5_tracks(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let max_plays = s.top_tracks.first().map(|t| t.play_count).unwrap_or(1).max(1);

    let mut list = column![
        text(format!("YOUR TOP 5 SONGS OF {}  ·  FULL RECAP", s.year))
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(14),
    ]
    .spacing(0)
    .width(Length::Fill);

    for (idx, tr) in s.top_tracks.iter().take(5).enumerate() {
        let rank = idx + 1;
        let p = tr.path.clone();
        let bar_w = ((tr.play_count as f32 / max_plays as f32) * progress * 240.0).clamp(16.0, 240.0);
        let col = if rank == 1 {
            rank_medal_color(1)
        } else {
            genre_palette_color(idx)
        };
        let disc_rot = if rank == 1 {
            iced::Radians(wrapped.tick as f32 * 0.014)
        } else {
            iced::Radians(0.0)
        };

        let row_btn = button(
            row![
                text(format!("#{rank}"))
                    .size(20)
                    .font(icons::ui_font_bold())
                    .color(rank_medal_color(rank))
                    .width(Length::Fixed(40.0)),
                image(wrapped.circular_cover_for(Some(&tr.path)))
                    .width(56)
                    .height(56)
                    .content_fit(iced::ContentFit::Cover)
                    .rotation(iced::Rotation::Floating(disc_rot)),
                Space::with_width(14),
                column![
                    text(&tr.title)
                        .size(16)
                        .font(icons::ui_font_for_bold(&tr.title))
                        .shaping(icons::shaping_for(&tr.title))
                        .color(theme::text()),
                    text(format!("{}  ·  {}", tr.artist, tr.album))
                        .size(12)
                        .font(icons::ui_font_for(&tr.artist))
                        .shaping(icons::shaping_for(&tr.artist))
                        .color(theme::subtext()),
                ]
                .spacing(3)
                .width(Length::Fill),
                Space::with_width(14),
                column![
                    text(format!(
                        "{} plays  ·  {}",
                        tr.play_count,
                        format_duration_hm(tr.estimated_minutes)
                    ))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::accent()),
                    Space::with_height(5),
                    container(Space::new(Length::Fixed(bar_w), Length::Fixed(6.0))).style(
                        move |_| iced::widget::container::Style {
                            background: Some(iced::Background::Color(col)),
                            border: iced::Border {
                                radius: 3.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                    ),
                ]
                .align_x(Alignment::End),
            ]
            .align_y(Alignment::Center),
        )
        .on_press(Message::WrappedPlayTrack(p))
        .padding([10, 16])
        .width(Length::Fill)
        .style(|_, status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if hovered {
                    theme::surface0()
                } else {
                    theme::with_alpha(theme::surface0(), 0.5)
                })),
                border: iced::Border {
                    color: if hovered { theme::accent() } else { theme::surface0() },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            }
        });

        list = list.push(row_btn).push(Space::with_height(10));
    }

    list.height(Length::Fill).into()
}

/// Slide 14/18: TOP 5 ALBUMS COUNTDOWN (#5 -> #4 -> #3 -> #2 -> #1 with Full Square LP Jacket + Peeking Vinyl!)
fn slide_albums_countdown(
    wrapped: &WrappedState,
    progress: f32,
    viz_bands: [f32; 36],
) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let total = s.top_albums.len().min(5);
    if total == 0 {
        return container(text("No album plays recorded").color(theme::overlay0()))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }

    let step = wrapped.countdown_step.min(total - 1);
    let item_idx = total - 1 - step;
    let rank = item_idx + 1;

    if rank == 1 && wrapped.is_showing_drumroll() {
        return number_one_drumroll_splash(
            wrapped,
            "TOP 5 ALBUMS COUNTDOWN",
            format!("And your #1 Album of {} is...", s.year),
            format!("Reveal #1 Album of {}", s.year),
            total,
            step,
        );
    }

    let al = &s.top_albums[item_idx];
    let medal = rank_medal_color(rank);

    let suspense_copy = match rank {
        5 => "A record you couldn't leave on the shelf.",
        4 => "A go-to front-to-back spin.",
        3 => "Bronze podium — pure replay value.",
        2 => "Runner-up album of the year.",
        _ => "Your #1 most-played record of the entire year.",
    };

    // Visually Distinct Album Art: Full Square Physical LP Jacket with Vinyl Disc Sliding Out Right!
    let square_jacket = container(
        image(wrapped.cover_for(al.sample_track_path.as_ref()))
            .width(204)
            .height(204)
            .content_fit(iced::ContentFit::Cover),
    )
    .padding(3)
    .style(move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::mantle())),
        border: iced::Border {
            color: medal,
            width: if rank == 1 { 2.5 } else { 1.5 },
            radius: 3.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            offset: [4.0, 6.0].into(),
            blur_radius: 18.0,
        },
        ..Default::default()
    });

    let lp_sleeve_stage = stack![
        Canvas::new(AlbumSleeveVinylCanvas {
            medal,
            progress,
            tick: wrapped.tick,
        })
        .width(Length::Fixed(256.0))
        .height(Length::Fixed(214.0)),
        container(square_jacket)
            .width(Length::Fixed(256.0))
            .height(Length::Fixed(214.0))
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Center),
    ];

    let song_playing = al
        .preview_track_title
        .as_deref()
        .or(al.sample_track_title.as_deref())
        .unwrap_or(&al.name);

    let details = column![
        icon_pill_badge(
            if rank == 1 { icons::ICON_CROWN } else { icons::ICON_CD },
            format!("#{rank} ALBUM OF {}", s.year),
            medal,
        ),
        Space::with_height(10),
        text(suspense_copy)
            .size(13)
            .font(icons::ui_font())
            .color(theme::subtext()),
        Space::with_height(8),
        text(&al.name)
            .size(if rank == 1 { 30 } else { 26 })
            .font(icons::ui_font_for_bold(&al.name))
            .shaping(icons::shaping_for(&al.name))
            .color(theme::text()),
        Space::with_height(4),
        text(&al.artist)
            .size(16)
            .font(icons::ui_font_for(&al.artist))
            .shaping(icons::shaping_for(&al.artist))
            .color(theme::subtext()),
        Space::with_height(14),
        row![
            pill_badge(format_duration_hm(al.minutes), medal),
            Space::with_width(8),
            pill_badge(format!("{} plays", al.plays), theme::blue()),
        ]
        .align_y(Alignment::Center),
        Space::with_height(12),
        row![
            text(icons::ICON_MUSIC)
                .font(icons::NERD_FONT_MONO)
                .size(12)
                .color(theme::green()),
            Space::with_width(6),
            text(format!("Now playing: {song_playing}"))
                .size(12)
                .font(icons::ui_font_for_bold(song_playing))
                .shaping(icons::shaping_for(song_playing))
                .color(theme::green()),
        ]
        .align_y(Alignment::Center),
    ]
    .width(Length::Fill);

    let main_card = container(
        row![
            big_rank_badge(rank, medal),
            Space::with_width(16),
            lp_sleeve_stage,
            Space::with_width(18),
            details,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([18, 22])
    .width(Length::Fill)
    .style(glass_card_style);

    let viz_card = container(
        Canvas::new(CountdownVisualizerCanvas {
            bands: viz_bands,
            accent_color: medal,
            tick: wrapped.tick,
        })
        .width(Length::Fill)
        .height(Length::Fixed(82.0)),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .style(glass_card_style);

    column![
        countdown_rank_strip("TOP 5 ALBUMS COUNTDOWN", total, step),
        Space::with_height(14),
        main_card,
        Space::with_height(14),
        viz_card,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 14/18: Top 5 Albums Cover Wall
fn slide_top_albums(wrapped: &WrappedState) -> Element<'_, Message> {
    let s = &wrapped.snapshot;

    let hero: Element<'_, Message> = if let Some(al1) = s.top_albums.first() {
        let cover = container(
            image(wrapped.cover_for(al1.sample_track_path.as_ref()))
                .width(196)
                .height(196)
                .content_fit(iced::ContentFit::Cover),
        )
        .padding(4)
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: rank_medal_color(1),
                width: 2.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        });

        let mut col = column![
            icon_pill_badge(
                icons::ICON_CD,
                format!("#1 ALBUM OF {}", s.year),
                rank_medal_color(1),
            ),
            Space::with_height(14),
            cover,
            Space::with_height(14),
            text(&al1.name)
                .size(20)
                .font(icons::ui_font_for_bold(&al1.name))
                .shaping(icons::shaping_for(&al1.name))
                .color(theme::text())
                .align_x(iced::alignment::Horizontal::Center),
            Space::with_height(4),
            text(&al1.artist)
                .size(14)
                .font(icons::ui_font_for(&al1.artist))
                .shaping(icons::shaping_for(&al1.artist))
                .color(theme::subtext()),
            Space::with_height(8),
            text(format!(
                "{}  ·  {} plays",
                format_duration_hm(al1.minutes),
                al1.plays
            ))
            .size(13)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        ]
        .align_x(Alignment::Center);

        if let Some(ref p) = al1.sample_track_path {
            col = col.push(Space::with_height(14)).push(primary_icon_button(
                Some(icons::ICON_PLAY),
                "Spin Album".to_string(),
                None,
                Message::WrappedPlayTrack(p.clone()),
            ));
        }

        container(col)
            .padding(20)
            .width(Length::FillPortion(5))
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(glass_card_style)
            .into()
    } else {
        container(text("No album data").color(theme::overlay0()))
            .width(Length::FillPortion(5))
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    };

    let make_album_tile = |rank: usize, idx: usize| -> Element<'_, Message> {
        if let Some(al) = s.top_albums.get(idx) {
            let tile_inner = row![
                image(wrapped.cover_for(al.sample_track_path.as_ref()))
                    .width(72)
                    .height(72)
                    .content_fit(iced::ContentFit::Cover),
                Space::with_width(14),
                column![
                    text(format!("#{rank}"))
                        .size(12)
                        .font(icons::ui_font_bold())
                        .color(rank_medal_color(rank)),
                    text(&al.name)
                        .size(15)
                        .font(icons::ui_font_for_bold(&al.name))
                        .shaping(icons::shaping_for(&al.name))
                        .color(theme::text()),
                    text(&al.artist)
                        .size(12)
                        .font(icons::ui_font_for(&al.artist))
                        .shaping(icons::shaping_for(&al.artist))
                        .color(theme::subtext()),
                    Space::with_height(3),
                    text(format!(
                        "{}  ·  {} plays",
                        format_duration_hm(al.minutes),
                        al.plays
                    ))
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(theme::accent()),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .align_y(Alignment::Center);

            if let Some(ref p) = al.sample_track_path {
                button(tile_inner)
                    .on_press(Message::WrappedPlayTrack(p.clone()))
                    .padding(12)
                    .width(Length::Fill)
                    .height(Length::FillPortion(1))
                    .style(|_, status| {
                        let hovered = matches!(status, iced::widget::button::Status::Hovered);
                        iced::widget::button::Style {
                            background: Some(iced::Background::Color(if hovered {
                                theme::surface0()
                            } else {
                                theme::with_alpha(theme::surface0(), 0.5)
                            })),
                            border: iced::Border {
                                color: if hovered { theme::accent() } else { theme::surface0() },
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                    .into()
            } else {
                container(tile_inner)
                    .padding(12)
                    .width(Length::Fill)
                    .height(Length::FillPortion(1))
                    .style(glass_card_style)
                    .into()
            }
        } else {
            Space::with_height(Length::FillPortion(1)).into()
        }
    };

    let commit_note = if s.habits.album_commitment_avg >= 6.0 {
        format!(
            "Full-Album Devotee  ·  avg {:.1} tracks spun per top album",
            s.habits.album_commitment_avg
        )
    } else if s.habits.album_commitment_avg > 0.0 {
        format!(
            "Curated Track Picker  ·  avg {:.1} tracks spun per top album",
            s.habits.album_commitment_avg
        )
    } else {
        "HEAVY ROTATION WALL".to_string()
    };

    let right_wall = column![
        text(commit_note)
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::subtext()),
        Space::with_height(10),
        make_album_tile(2, 1),
        Space::with_height(10),
        make_album_tile(3, 2),
        Space::with_height(10),
        make_album_tile(4, 3),
        Space::with_height(10),
        make_album_tile(5, 4),
    ]
    .width(Length::FillPortion(6))
    .height(Length::Fill);

    column![
        text(format!("YOUR TOP 5 ALBUMS OF {}  ·  FULL RECAP", s.year))
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(10),
        row![hero, Space::with_width(16), right_wall]
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 16/18: TOP 5 ARTISTS COUNTDOWN (#5 -> #4 -> #3 -> #2 -> #1 with 2x2 Album Collage Mosaic!)
fn slide_artists_countdown(wrapped: &WrappedState, viz_bands: [f32; 36]) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let total = s.top_artists.len().min(5);
    if total == 0 {
        return container(text("No artist data recorded").color(theme::overlay0()))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }

    let step = wrapped.countdown_step.min(total - 1);
    let item_idx = total - 1 - step;
    let rank = item_idx + 1;

    if rank == 1 && wrapped.is_showing_drumroll() {
        return number_one_drumroll_splash(
            wrapped,
            "TOP 5 ARTISTS COUNTDOWN",
            format!("And your #1 Artist of {} is...", s.year),
            format!("Reveal #1 Artist of {}", s.year),
            total,
            step,
        );
    }

    let a = &s.top_artists[item_idx];
    let medal = rank_medal_color(rank);

    let suspense_copy = match rank {
        5 => "Opening your inner circle of favorites.",
        4 => "A steady fixture in your daily listening.",
        3 => "Top 3 royalty — unmistakable chemistry.",
        2 => "Right behind the throne all year long.",
        _ => "You and this artist had a moment. Your undisputed #1.",
    };

    // Visually Distinct Artist Art: 2x2 Multi-Album Discography Collage!
    let collage = artist_collage_widget(wrapped, a, 212.0, medal, rank == 1);

    let mut name_row = row![text(&a.name)
        .size(if rank == 1 { 34 } else { 28 })
        .font(icons::ui_font_for_bold(&a.name))
        .shaping(icons::shaping_for(&a.name))
        .color(theme::text())]
    .align_y(Alignment::Center);

    if let Some(ref tier) = a.highest_tier {
        name_row = name_row.push(Space::with_width(12)).push(
            image(icons::award_handle("All-Time", tier))
                .width(26)
                .height(26),
        );
    }

    let song_playing = a
        .preview_track_title
        .as_deref()
        .or(a.top_track_title.as_deref())
        .unwrap_or(&a.name);

    let mut details = column![
        icon_pill_badge(
            if rank == 1 { icons::ICON_CROWN } else { icons::ICON_PERSON },
            format!("#{rank} ARTIST OF {}", s.year),
            medal,
        ),
        Space::with_height(10),
        text(suspense_copy)
            .size(13)
            .font(icons::ui_font())
            .color(theme::subtext()),
        Space::with_height(8),
        name_row,
        Space::with_height(14),
        row![
            pill_badge(format_duration_hm(a.minutes), medal),
            Space::with_width(8),
            pill_badge(format!("{:.1}% of your year", a.share_pct), theme::blue()),
            Space::with_width(8),
            pill_badge(format!("{} plays", a.plays), theme::green()),
        ]
        .align_y(Alignment::Center),
        Space::with_height(12),
        row![
            text(icons::ICON_MUSIC)
                .font(icons::NERD_FONT_MONO)
                .size(12)
                .color(theme::green()),
            Space::with_width(6),
            text(format!("Now playing: {song_playing}"))
                .size(12)
                .font(icons::ui_font_for_bold(song_playing))
                .shaping(icons::shaping_for(song_playing))
                .color(theme::green()),
        ]
        .align_y(Alignment::Center),
    ]
    .width(Length::Fill);

    if rank == 1 && s.habits.top_artist_unique_tracks > 0 {
        details = details.push(Space::with_height(6)).push(
            text(format!(
                "{} distinct tracks across {} albums spun",
                s.habits.top_artist_unique_tracks,
                s.habits.top_artist_unique_albums.max(1)
            ))
            .size(12)
            .font(icons::ui_font())
            .color(theme::subtext()),
        );
    }

    let main_card = container(
        row![
            big_rank_badge(rank, medal),
            Space::with_width(18),
            collage,
            Space::with_width(24),
            details,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([18, 22])
    .width(Length::Fill)
    .style(glass_card_style);

    let viz_card = container(
        Canvas::new(CountdownVisualizerCanvas {
            bands: viz_bands,
            accent_color: medal,
            tick: wrapped.tick,
        })
        .width(Length::Fill)
        .height(Length::Fixed(82.0)),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .style(glass_card_style);

    column![
        countdown_rank_strip("TOP 5 ARTISTS COUNTDOWN", total, step),
        Space::with_height(14),
        main_card,
        Space::with_height(14),
        viz_card,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Slide 16/18: Top 5 Artists Podium
fn slide_top_5_artists(wrapped: &WrappedState, progress: f32) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let max_mins = s.top_artists.first().map(|a| a.minutes).unwrap_or(1.0).max(1.0);

    let mut podium = column![
        text(format!("YOUR TOP 5 ARTISTS OF {}  ·  FULL RECAP", s.year))
            .size(12)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(14),
    ]
    .spacing(0)
    .width(Length::Fill);

    for (i, a) in s.top_artists.iter().take(5).enumerate() {
        let rank = i + 1;
        let frac = ((a.minutes / max_mins) as f32 * progress).clamp(0.06, 1.0);
        let bar_w = (frac * 360.0).max(20.0);
        let bar_col = if rank == 1 {
            rank_medal_color(1)
        } else {
            genre_palette_color(i)
        };

        let top_song_sub = a
            .top_track_title
            .as_deref()
            .map(|t| format!("Top track: {t}"))
            .unwrap_or_else(|| format!("{} plays", a.plays));

        let card_inner = row![
            text(format!("#{rank}"))
                .size(20)
                .font(icons::ui_font_bold())
                .color(rank_medal_color(rank))
                .width(Length::Fixed(38.0)),
            artist_collage_widget(wrapped, a, 58.0, rank_medal_color(rank), rank == 1),
            Space::with_width(14),
            column![
                row![
                    text(&a.name)
                        .size(16)
                        .font(icons::ui_font_for_bold(&a.name))
                        .shaping(icons::shaping_for(&a.name))
                        .color(theme::text()),
                    Space::with_width(8),
                    text(format!("({:.1}%)", a.share_pct))
                        .size(12)
                        .font(icons::ui_font())
                        .color(theme::subtext()),
                ]
                .align_y(Alignment::Center),
                Space::with_height(3),
                text(top_song_sub.clone())
                    .size(12)
                    .font(icons::ui_font_for(&top_song_sub))
                    .shaping(icons::shaping_for(&top_song_sub))
                    .color(theme::subtext()),
            ]
            .width(Length::Fill),
            Space::with_width(14),
            column![
                text(format!("{}  ·  {} plays", format_duration_hm(a.minutes), a.plays))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::accent()),
                Space::with_height(6),
                container(Space::new(Length::Fixed(bar_w), Length::Fixed(7.0))).style(
                    move |_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(bar_col)),
                        border: iced::Border {
                            radius: 4.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ),
            ]
            .align_x(Alignment::End),
        ]
        .align_y(Alignment::Center);

        let item: Element<'_, Message> = if let Some(ref p) = a.top_track_path {
            button(card_inner)
                .on_press(Message::WrappedPlayTrack(p.clone()))
                .padding([10, 16])
                .width(Length::Fill)
                .style(|_, status| {
                    let hovered = matches!(status, iced::widget::button::Status::Hovered);
                    iced::widget::button::Style {
                        background: Some(iced::Background::Color(if hovered {
                            theme::surface0()
                        } else {
                            theme::with_alpha(theme::surface0(), 0.5)
                        })),
                        border: iced::Border {
                            color: if hovered { theme::accent() } else { theme::surface0() },
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                })
                .into()
        } else {
            container(card_inner)
                .padding([10, 16])
                .width(Length::Fill)
                .style(glass_card_style)
                .into()
        };

        podium = podium.push(item).push(Space::with_height(10));
    }

    podium.height(Length::Fill).into()
}

/// Helper: Metallic highlight color for each Trophy Tier
fn trophy_tier_color(tier: &str) -> Color {
    match tier {
        t if t.contains("Legendary") => Color::from_rgb(0.84, 0.48, 0.98),
        t if t.contains("Platinum") => Color::from_rgb(0.42, 0.88, 0.98),
        t if t.contains("Gold") => Color::from_rgb(0.98, 0.80, 0.28),
        t if t.contains("Silver") => Color::from_rgb(0.76, 0.82, 0.92),
        _ => Color::from_rgb(0.86, 0.56, 0.34),
    }
}

/// Slide 10/18 (Before Top 5s!): Visual Listener Archetype DNA + Glowing 2-Column Trophy Cabinet
fn slide_archetype_and_trophies(
    wrapped: &WrappedState,
    progress: f32,
    bass: f32,
) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let arch = &s.archetype;

    // 4-Axis Listener DNA Meters (visual proof of why you earned your archetype!)
    let endurance_pct = ((s.longest_session_minutes / 240.0) as f32).clamp(0.12, 1.0);
    let exploration_pct = (s.genre_deep_dive.diversity_score as f32 / 100.0).clamp(0.12, 1.0);
    let consistency_pct = (s.longest_streak_days as f32 / 30.0).clamp(0.12, 1.0);
    let devotion_pct = (s
        .top_artists
        .first()
        .map(|a| a.share_pct)
        .unwrap_or(15.0)
        / 35.0)
        .clamp(0.12, 1.0);

    let dna_bar = |label: &'static str, val_text: String, frac: f32, col: Color| {
        let filled_w = (frac * progress * 195.0).clamp(14.0, 195.0);
        column![
            row![
                text(label)
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(theme::subtext())
                    .width(Length::Fill),
                text(val_text)
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(col),
            ]
            .align_y(Alignment::Center),
            Space::with_height(3),
            container(
                container(Space::new(Length::Fixed(filled_w), Length::Fixed(6.0))).style(
                    move |_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(col)),
                        border: iced::Border {
                            radius: 3.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ),
            )
            .width(Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]
        .width(Length::Fill)
    };

    let dna_panel = container(
        column![
            dna_bar(
                "ENDURANCE",
                format_duration_hm(s.longest_session_minutes),
                endurance_pct,
                theme::accent(),
            ),
            Space::with_height(7),
            dna_bar(
                "EXPLORATION",
                format!("{} genres", s.unique_genres),
                exploration_pct,
                theme::blue(),
            ),
            Space::with_height(7),
            dna_bar(
                "CONSISTENCY",
                format!("{}-day streak", s.longest_streak_days),
                consistency_pct,
                theme::green(),
            ),
            Space::with_height(7),
            dna_bar(
                "DEVOTION",
                format!(
                    "{:.0}% top artist",
                    s.top_artists.first().map(|a| a.share_pct).unwrap_or(0.0)
                ),
                devotion_pct,
                theme::yellow(),
            ),
        ]
        .spacing(0),
    )
    .padding([12, 14])
    .width(Length::Fill)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(
            theme::mantle(),
            0.78,
        ))),
        border: iced::Border {
            color: theme::surface0(),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    });

    let left_card = container(
        column![
            icon_pill_badge(
                icons::ICON_CROWN,
                "YOUR LISTENER ARCHETYPE".to_string(),
                theme::accent(),
            ),
            Space::with_height(8),
            Canvas::new(KineticArchetypeCanvas {
                kind_id: arch.kind_id.clone(),
                tick: wrapped.tick,
                bass,
            })
            .width(Length::Fixed(148.0))
            .height(Length::Fixed(148.0)),
            Space::with_height(6),
            text(&arch.title)
                .size(26)
                .font(icons::ui_font_bold())
                .color(theme::text())
                .align_x(iced::alignment::Horizontal::Center),
            Space::with_height(2),
            text(&arch.subtitle)
                .size(13)
                .font(icons::ui_font_bold())
                .color(theme::blue())
                .align_x(iced::alignment::Horizontal::Center),
            Space::with_height(6),
            text(&arch.tagline)
                .size(12)
                .font(icons::ui_font())
                .color(theme::subtext())
                .align_x(iced::alignment::Horizontal::Center),
            Space::with_height(12),
            dna_panel,
        ]
        .align_x(Alignment::Center)
        .width(Length::Fill),
    )
    .padding(18)
    .width(Length::FillPortion(5))
    .height(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Center)
    .style(glass_card_style);

    // Count milestones by tier for the glowing Tier Medal Summary Strip
    let mut c_leg = 0usize;
    let mut c_plat = 0usize;
    let mut c_gold = 0usize;
    let mut c_silv = 0usize;
    let mut c_brz = 0usize;
    for tr in &s.trophies_this_year {
        if tr.tier.contains("Legendary") {
            c_leg += 1;
        } else if tr.tier.contains("Platinum") {
            c_plat += 1;
        } else if tr.tier.contains("Gold") {
            c_gold += 1;
        } else if tr.tier.contains("Silver") {
            c_silv += 1;
        } else {
            c_brz += 1;
        }
    }

    let mut tier_strip = row![].spacing(8).align_y(Alignment::Center);
    for (label, count, tier_key) in [
        ("Legendary", c_leg, "Legendary Gem"),
        ("Platinum", c_plat, "Platinum Crown"),
        ("Gold", c_gold, "Gold Trophy"),
        ("Silver", c_silv, "Silver Trophy"),
        ("Bronze", c_brz, "Bronze Trophy"),
    ] {
        if count > 0 {
            let tcol = trophy_tier_color(tier_key);
            tier_strip = tier_strip.push(
                container(
                    row![
                        image(icons::award_handle("All-Time", tier_key))
                            .width(16)
                            .height(16),
                        Space::with_width(5),
                        text(format!("{count} {label}"))
                            .size(11)
                            .font(icons::ui_font_bold())
                            .color(tcol),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([4, 9])
                .style(move |_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::with_alpha(tcol, 0.14))),
                    border: iced::Border {
                        color: theme::with_alpha(tcol, 0.5),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }
    }

    // 2-Column Glowing Metallic Trophy Cabinet Grid
    let mut cabinet_grid = column![].spacing(10);
    if s.trophies_this_year.is_empty() {
        cabinet_grid = cabinet_grid.push(
            text("Keep spinning your favorites to unlock Bronze, Silver, Gold, Platinum, and Legendary trophies next year!")
                .size(13)
                .font(icons::ui_font())
                .color(theme::subtext()),
        );
    } else {
        let trophies: Vec<&crate::wrapped::WrappedTrophy> =
            s.trophies_this_year.iter().take(12).collect();
        for pair in trophies.chunks(2) {
            let mut r = row![].spacing(10).width(Length::Fill);
            for tr in pair {
                let tcol = trophy_tier_color(&tr.tier);
                let tile = container(
                    row![
                        container(
                            image(icons::award_handle("All-Time", &tr.tier))
                                .width(34)
                                .height(34),
                        )
                        .padding(6)
                        .style(move |_| iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::with_alpha(
                                tcol, 0.15,
                            ))),
                            border: iced::Border {
                                color: theme::with_alpha(tcol, 0.55),
                                width: 1.0,
                                radius: 6.0.into(),
                            },
                            ..Default::default()
                        }),
                        Space::with_width(10),
                        column![
                            text(&tr.entity_name)
                                .size(13)
                                .font(icons::ui_font_for_bold(&tr.entity_name))
                                .shaping(icons::shaping_for(&tr.entity_name))
                                .color(theme::text()),
                            text(format!("{}  ·  {}", tr.entity_type, tr.tier))
                                .size(10)
                                .font(icons::ui_font_bold())
                                .color(tcol),
                            Space::with_height(2),
                            text(format!("{} plays", tr.plays))
                                .size(11)
                                .font(icons::ui_font())
                                .color(theme::subtext()),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([10, 12])
                .width(Length::FillPortion(1))
                .style(move |_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::with_alpha(
                        theme::mantle(),
                        0.9,
                    ))),
                    border: iced::Border {
                        color: theme::with_alpha(tcol, 0.45),
                        width: 1.2,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                });
                r = r.push(tile);
            }
            if pair.len() == 1 {
                r = r.push(Space::with_width(Length::FillPortion(1)));
            }
            cabinet_grid = cabinet_grid.push(r);
        }
    }

    let right_card = container(
        column![
            row![
                text(format!("{} TROPHY CABINET", s.year))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(theme::accent()),
                Space::with_width(Length::Fill),
                pill_badge(
                    format!("{} milestones hit", s.total_trophies_this_year),
                    theme::yellow(),
                ),
            ]
            .align_y(Alignment::Center),
            Space::with_height(10),
            tier_strip,
            Space::with_height(12),
            scrollable(cabinet_grid).height(Length::Fill),
        ]
        .spacing(0),
    )
    .padding(18)
    .width(Length::FillPortion(6))
    .height(Length::Fill)
    .style(glass_card_style);

    row![left_card, Space::with_width(16), right_card]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Slide 18/18: Celebratory Grand Finale — "That's a Wrap!" Hall of Fame & Keepsake Bar
fn slide_finale_poster(wrapped: &WrappedState) -> Element<'_, Message> {
    let s = &wrapped.snapshot;
    let next_year = s.year + 1;
    let gold = Color::from_rgb(0.98, 0.80, 0.28);
    let top_genre = s
        .top_genres
        .first()
        .map(|g| g.name.as_str())
        .unwrap_or("Music");

    // 1. Celebratory Hero Header ("That's a Wrap on YYYY!")
    let age_pill: Element<'_, Message> = if let Some(ref ma) = s.musical_age {
        pill_badge(format!("Musical Age {}", ma.musical_age), theme::blue())
    } else {
        pill_badge(
            format!("Diversity {}/100", s.genre_deep_dive.diversity_score),
            theme::blue(),
        )
    };

    let hero_banner = container(
        row![
            column![
                row![
                    icon_pill_badge(
                        icons::ICON_CROWN,
                        format!("THAT'S A WRAP ON {}", s.year),
                        gold,
                    ),
                    Space::with_width(8),
                    pill_badge(format!("Top Genre: {top_genre}"), theme::accent()),
                    Space::with_width(8),
                    age_pill,
                ]
                .align_y(Alignment::Center),
                Space::with_height(8),
                text(format!("omaTUNES Wrapped {} — Done!", s.year))
                    .size(28)
                    .font(icons::ui_font_bold())
                    .color(theme::text()),
                Space::with_height(3),
                text(format!(
                    "{:.0} hours across {} listening days — thanks for spinning your own music. See you in {next_year}!",
                    s.total_minutes / 60.0,
                    s.active_days
                ))
                .size(13)
                .font(icons::ui_font())
                .color(theme::subtext()),
            ]
            .width(Length::Fill),
            Space::with_width(14),
            container(
                column![
                    text("ARCHETYPE")
                        .size(10)
                        .font(icons::ui_font_bold())
                        .color(theme::subtext()),
                    Space::with_height(2),
                    text(&s.archetype.title)
                        .size(16)
                        .font(icons::ui_font_bold())
                        .color(theme::accent()),
                    text(&s.archetype.subtitle)
                        .size(11)
                        .font(icons::ui_font())
                        .color(theme::subtext()),
                ]
                .align_x(Alignment::End),
            )
            .padding([10, 14])
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    color: theme::with_alpha(theme::accent(), 0.4),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            }),
        ]
        .align_y(Alignment::Center),
    )
    .padding([14, 18])
    .width(Length::Fill)
    .style(move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(
            theme::surface0(),
            0.58,
        ))),
        border: iced::Border {
            color: theme::with_alpha(gold, 0.5),
            width: 1.5,
            radius: 8.0.into(),
        },
        ..Default::default()
    });

    // 2. Hall of Fame Triptych: #1 Song (Spinning Vinyl) · #1 Album (Square LP) · #1 Artist (2x2 Collage)
    fn make_crown_card<'a>(
        badge: &'static str,
        badge_col: Color,
        title: String,
        subtitle: String,
        meta: String,
        visual: Element<'a, Message>,
        play_path: Option<PathBuf>,
    ) -> Element<'a, Message> {
        let body = row![
            visual,
            Space::with_width(12),
            column![
                text(badge)
                    .size(10)
                    .font(icons::ui_font_bold())
                    .color(badge_col),
                Space::with_height(2),
                text(title.clone())
                    .size(15)
                    .font(icons::ui_font_for_bold(&title))
                    .shaping(icons::shaping_for(&title))
                    .color(theme::text()),
                text(subtitle.clone())
                    .size(12)
                    .font(icons::ui_font_for(&subtitle))
                    .shaping(icons::shaping_for(&subtitle))
                    .color(theme::subtext()),
                Space::with_height(2),
                text(meta)
                    .size(11)
                    .font(icons::ui_font_bold())
                    .color(badge_col),
            ]
            .spacing(1)
            .width(Length::Fill),
        ]
        .align_y(Alignment::Center);

        if let Some(p) = play_path {
            button(body)
                .on_press(Message::WrappedPlayTrack(p))
                .padding([10, 12])
                .width(Length::FillPortion(1))
                .style(move |_, status| {
                    let hovered = matches!(status, iced::widget::button::Status::Hovered);
                    iced::widget::button::Style {
                        background: Some(iced::Background::Color(if hovered {
                            theme::surface0()
                        } else {
                            theme::with_alpha(theme::surface0(), 0.5)
                        })),
                        border: iced::Border {
                            color: if hovered {
                                badge_col
                            } else {
                                theme::with_alpha(badge_col, 0.35)
                            },
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                })
                .into()
        } else {
            container(body)
                .padding([10, 12])
                .width(Length::FillPortion(1))
                .style(glass_card_style)
                .into()
        }
    }

    let song_card = if let Some(t) = s.top_tracks.first() {
        let vinyl: Element<'_, Message> = image(wrapped.circular_cover_for(Some(&t.path)))
            .width(60)
            .height(60)
            .content_fit(iced::ContentFit::Cover)
            .rotation(iced::Rotation::Floating(iced::Radians(
                wrapped.tick as f32 * 0.014,
            )))
            .into();
        make_crown_card(
            "#1 SONG",
            gold,
            t.title.clone(),
            t.artist.clone(),
            format!("{} plays", t.play_count),
            vinyl,
            Some(t.path.clone()),
        )
    } else {
        make_crown_card(
            "#1 SONG",
            gold,
            "—".into(),
            "".into(),
            "".into(),
            Space::with_width(60).into(),
            None,
        )
    };

    let album_card = if let Some(al) = s.top_albums.first() {
        let accent_col = theme::accent();
        let sq: Element<'_, Message> = container(
            image(wrapped.cover_for(al.sample_track_path.as_ref()))
                .width(56)
                .height(56)
                .content_fit(iced::ContentFit::Cover),
        )
        .padding(2)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::mantle())),
            border: iced::Border {
                color: theme::with_alpha(accent_col, 0.8),
                width: 1.5,
                radius: 3.0.into(),
            },
            ..Default::default()
        })
        .into();
        make_crown_card(
            "#1 ALBUM",
            accent_col,
            al.name.clone(),
            al.artist.clone(),
            format!("{} · {} plays", format_duration_hm(al.minutes), al.plays),
            sq,
            al.preview_track_path
                .clone()
                .or_else(|| al.sample_track_path.clone()),
        )
    } else {
        make_crown_card(
            "#1 ALBUM",
            theme::accent(),
            "—".into(),
            "".into(),
            "".into(),
            Space::with_width(60).into(),
            None,
        )
    };

    let artist_card = if let Some(a) = s.top_artists.first() {
        let collage = artist_collage_widget(wrapped, a, 60.0, theme::blue(), false);
        make_crown_card(
            "#1 ARTIST",
            theme::blue(),
            a.name.clone(),
            format!("{:.1}% of your year", a.share_pct),
            format!("{} · {} plays", format_duration_hm(a.minutes), a.plays),
            collage,
            a.preview_track_path
                .clone()
                .or_else(|| a.top_track_path.clone()),
        )
    } else {
        make_crown_card(
            "#1 ARTIST",
            theme::blue(),
            "—".into(),
            "".into(),
            "".into(),
            Space::with_width(60).into(),
            None,
        )
    };

    let triptych = row![
        song_card,
        Space::with_width(10),
        album_card,
        Space::with_width(10),
        artist_card,
    ]
    .width(Length::Fill);

    // 3. Keepsake Poster Trio: Top 5 Artists | Top 5 Songs | Year at a Glance
    let mut artists_col = column![
        text("TOP 5 ARTISTS")
            .size(11)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(6),
    ]
    .spacing(0);
    for (i, a) in s.top_artists.iter().take(5).enumerate() {
        artists_col = artists_col.push(
            row![
                text(format!("#{}", i + 1))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(rank_medal_color(i + 1))
                    .width(Length::Fixed(24.0)),
                text(&a.name)
                    .size(13)
                    .font(icons::ui_font_for_bold(&a.name))
                    .shaping(icons::shaping_for(&a.name))
                    .color(theme::text())
                    .width(Length::Fill),
                text(format_duration_hm(a.minutes))
                    .size(11)
                    .font(icons::ui_font())
                    .color(theme::subtext()),
            ]
            .align_y(Alignment::Center)
            .padding([3, 0]),
        );
    }

    let mut tracks_col = column![
        text("TOP 5 TRACKS")
            .size(11)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(6),
    ]
    .spacing(0);
    for (i, t) in s.top_tracks.iter().take(5).enumerate() {
        tracks_col = tracks_col.push(
            row![
                text(format!("#{}", i + 1))
                    .size(12)
                    .font(icons::ui_font_bold())
                    .color(rank_medal_color(i + 1))
                    .width(Length::Fixed(24.0)),
                text(&t.title)
                    .size(13)
                    .font(icons::ui_font_for_bold(&t.title))
                    .shaping(icons::shaping_for(&t.title))
                    .color(theme::text())
                    .width(Length::Fill),
                text(format!("{}x", t.play_count))
                    .size(11)
                    .font(icons::ui_font())
                    .color(theme::subtext()),
            ]
            .align_y(Alignment::Center)
            .padding([3, 0]),
        );
    }

    let glance_row = |label: &'static str, value: String, col: Color| {
        row![
            text(label)
                .size(12)
                .font(icons::ui_font())
                .color(theme::subtext())
                .width(Length::Fill),
            text(value)
                .size(12)
                .font(icons::ui_font_bold())
                .color(col),
        ]
        .align_y(Alignment::Center)
        .padding([3, 0])
    };

    let glance_col = column![
        text("YEAR AT A GLANCE")
            .size(11)
            .font(icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(6),
        glance_row(
            "Minutes Spun",
            format_comma_u64(s.total_minutes.round() as u64),
            theme::accent(),
        ),
        glance_row(
            "Total Plays",
            format_comma_u64(s.total_plays as u64),
            theme::blue(),
        ),
        glance_row(
            "Longest Streak",
            format!("{} days", s.longest_streak_days),
            theme::yellow(),
        ),
        glance_row(
            "Peak Marathon",
            format_duration_hm(s.longest_session_minutes),
            theme::green(),
        ),
        glance_row(
            "Trophies Earned",
            format!("{} milestones", s.total_trophies_this_year),
            gold,
        ),
        Space::with_height(4),
        text("100% offline  ·  omaTUNES")
            .size(10)
            .font(icons::ui_font())
            .color(theme::overlay0()),
    ]
    .spacing(0);

    let panel_style = |_: &iced::Theme| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(
            theme::mantle(),
            0.88,
        ))),
        border: iced::Border {
            color: theme::surface0(),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    };

    let recap_row = row![
        container(artists_col)
            .padding(14)
            .width(Length::FillPortion(4))
            .height(Length::Fill)
            .style(panel_style),
        Space::with_width(10),
        container(tracks_col)
            .padding(14)
            .width(Length::FillPortion(4))
            .height(Length::Fill)
            .style(panel_style),
        Space::with_width(10),
        container(glance_col)
            .padding(14)
            .width(Length::FillPortion(3))
            .height(Length::Fill)
            .style(panel_style),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    // 4. Bottom Action Bar: Save Top 100 Playlist, Export Poster, Copy Poster, Replay
    let playlist_btn: Element<'_, Message> = if let Some((ref name, count)) = wrapped.playlist_created
    {
        icon_pill_badge(
            icons::ICON_CHECK,
            format!("Saved \"{name}\" ({count} songs)"),
            theme::green(),
        )
    } else {
        primary_icon_button(
            Some(icons::ICON_PLAYLIST_PLUS),
            format!("Create \"Wrapped {} — Top 100\" Playlist", s.year),
            None,
            Message::WrappedCreateTopPlaylist(s.year),
        )
    };

    let actions = row![
        playlist_btn,
        Space::with_width(10),
        secondary_icon_button(
            Some(icons::ICON_FOLDER),
            "Save Poster".to_string(),
            Message::WrappedSavePoster,
        ),
        Space::with_width(10),
        secondary_icon_button(
            Some(icons::ICON_COPY),
            "Copy Poster".to_string(),
            Message::WrappedCopyPoster,
        ),
        Space::with_width(Length::Fill),
        secondary_icon_button(
            Some(icons::ICON_REPEAT),
            "Replay".to_string(),
            Message::WrappedGoToSlide(0),
        ),
    ]
    .align_y(Alignment::Center);

    let mut col = column![
        hero_banner,
        Space::with_height(10),
        triptych,
        Space::with_height(10),
        recap_row,
        Space::with_height(12),
        actions,
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    if let Some(ref msg) = wrapped.poster_status {
        col = col.push(Space::with_height(6)).push(
            text(msg)
                .size(12)
                .font(icons::ui_font_bold())
                .color(theme::green()),
        );
    }

    col.into()
}

// ── Pre-Wrapped 5-Day Countdown Present & New Year's Burst-Open Stage ────────

#[derive(Debug, Clone)]
pub struct WrappedCountdownState {
    pub target_year: u32,
    /// `5..=1` during Dec 27–31 countdown; `0` on Jan 1 for the Burst-Open unboxing animation!
    pub days_remaining: u32,
    /// True on the very first auto-popup of the season (uses the "Christmas may be over..." opener).
    pub is_first_popup: bool,
    pub tick: u32,
    /// True only when running in the isolated test-environment countdown simulator.
    pub sim_mode: bool,
}

impl WrappedCountdownState {
    /// Tick at which the Day-0 Burst-Open animation automatically transitions to Slide 1 of Wrapped.
    pub const BURST_COMPLETE_TICK: u32 = 82;

    pub fn new(target_year: u32, days_remaining: u32, is_first_popup: bool, sim_mode: bool) -> Self {
        Self {
            target_year,
            days_remaining,
            is_first_popup,
            tick: 0,
            sim_mode,
        }
    }
}

struct CountdownGiftCanvas {
    days_remaining: u32,
    tick: u32,
}

impl canvas::Program<Message> for CountdownGiftCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let cx = w * 0.5;
        let base_cy = h * 0.62;
        let t = self.tick as f32 * 0.033;
        let gold = Color::from_rgb(0.98, 0.80, 0.28);
        let gold_bright = Color::from_rgb(1.0, 0.92, 0.58);
        let gold_dark = Color::from_rgb(0.76, 0.56, 0.14);

        let d = self.days_remaining;
        let is_burst_mode = d == 0;
        let burst_tick = self.tick.saturating_sub(26);
        let has_burst = is_burst_mode && self.tick >= 26;
        let burst_p = if has_burst {
            (burst_tick as f32 / 52.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let burst_ease = 1.0 - (1.0 - burst_p).powi(3);

        // 1. Twinkling twilight starfield backdrop
        for i in 0..34 {
            let f = i as f32;
            let sx = (((f * 137.5) % 100.0) / 100.0) * w;
            let sy = (((f * 73.1 + t * 2.2) % 100.0) / 100.0) * h;
            let tw = ((t * 2.4 + f * 1.9).sin() * 0.5 + 0.5).powi(2);
            let col = if i % 3 == 0 { gold } else if i % 3 == 1 { theme::accent() } else { theme::text() };
            frame.fill(
                &Path::circle(Point::new(sx, sy), 1.3 + (i % 3) as f32 * 0.6),
                theme::with_alpha(col, 0.12 + tw * 0.35),
            );
        }

        // 2. Escalating scale & energy across 5 -> 4 -> 3 -> 2 -> 1 -> 0!
        let base_scale = match d {
            5 => 0.54f32,
            4 => 0.72,
            3 => 0.90,
            2 => 1.08,
            1 => 1.24,
            _ => 1.28,
        };
        let pressure_pulse = match d {
            5 => 1.0 + (t * 1.6).sin() * 0.012,
            4 => 1.0 + (t * 2.5).sin() * 0.022,
            3 => 1.0 + (t * 3.8).sin() * 0.032,
            2 => 1.0 + (t * 5.2).sin() * 0.045,
            1 => 1.0 + (t * 7.5).sin() * 0.055,
            _ => {
                if !has_burst {
                    1.0 + (t * 14.0).sin() * 0.065 + (self.tick as f32 / 26.0) * 0.08
                } else {
                    1.0 + (1.0 - burst_ease) * 0.10
                }
            }
        };
        let scale = base_scale * pressure_pulse;

        // Shake & playful hop offsets
        let (shake_x, hop_y) = match d {
            5 => {
                // Occasional gentle wiggle every ~2.6s
                let cycle = (t % 2.6) / 2.6;
                let w_amt = if cycle < 0.22 {
                    (cycle / 0.22 * std::f32::consts::TAU * 2.0).sin() * 2.2
                } else {
                    0.0
                };
                (w_amt, 0.0)
            }
            4 => {
                let cycle = (t % 1.8) / 1.8;
                let w_amt = if cycle < 0.32 {
                    (cycle / 0.32 * std::f32::consts::TAU * 2.5).sin() * 3.8
                } else {
                    0.0
                };
                let hop = if cycle < 0.32 {
                    (cycle / 0.32 * std::f32::consts::PI).sin() * 5.0
                } else {
                    0.0
                };
                (w_amt, hop)
            }
            3 => (
                (t * 9.0).sin() * 2.8,
                ((t * 4.5).sin().abs()) * 6.5,
            ),
            2 => (
                (t * 15.0).sin() * 4.6,
                ((t * 6.5).sin().abs()) * 9.0,
            ),
            1 => (
                (t * 24.0).sin() * 6.5,
                ((t * 9.0).sin().abs()) * 11.0,
            ),
            _ => {
                if !has_burst {
                    let ramp = (self.tick as f32 / 26.0).clamp(0.0, 1.0);
                    ((t * 38.0).sin() * (5.0 + ramp * 9.0), ramp * 6.0)
                } else {
                    (0.0, 0.0)
                }
            }
        };

        let box_w = 132.0 * scale;
        let box_h = 104.0 * scale;
        let bx = cx - box_w * 0.5 + shake_x;
        let by = base_cy - box_h * 0.5 - hop_y;
        let box_center = Point::new(cx + shake_x, base_cy - hop_y);

        // 3. Radial warm aura behind the gift (grows hotter each day!)
        let aura_intensity = match d {
            5 => 0.09f32,
            4 => 0.13,
            3 => 0.18,
            2 => 0.24,
            1 => 0.32,
            _ => if has_burst { 0.45 * (1.0 - burst_p * 0.35) } else { 0.38 },
        };
        let aura_r = (box_w.max(box_h) * 1.45) + if has_burst { burst_ease * 120.0 } else { 0.0 };
        for step in (1..=5).rev() {
            let frac = step as f32 / 5.0;
            let col = if step % 2 == 0 { gold } else { theme::accent() };
            frame.fill(
                &Path::circle(box_center, aura_r * frac),
                theme::with_alpha(col, aura_intensity * (1.0 - frac * 0.72)),
            );
        }

        // 4. Floor shadow
        let shadow_w = box_w * (1.12 - hop_y * 0.008).clamp(0.85, 1.15);
        let shadow_y = base_cy + box_h * 0.5 + 10.0;
        let mut sh = canvas::path::Builder::new();
        sh.ellipse(canvas::path::arc::Elliptical {
            center: Point::new(cx + shake_x * 0.3, shadow_y),
            radii: iced::Vector::new(shadow_w * 0.55, 11.0 * scale.clamp(0.7, 1.2)),
            rotation: iced::Radians(0.0),
            start_angle: iced::Radians(0.0),
            end_angle: iced::Radians(std::f32::consts::TAU),
        });
        frame.fill(&sh.build(), Color::from_rgba(0.0, 0.0, 0.0, 0.34));

        // 5. Light beams leaking from under the lid (Days 3, 2, 1 & Day 0 Burst!)
        let seam_y = by + 2.0;
        let beam_count = match d {
            5 | 4 => 0usize,
            3 => 3,
            2 => 5,
            1 => 7,
            _ => if has_burst { 11 } else { 9 },
        };
        if beam_count > 0 {
            let beam_len = match d {
                3 => 62.0,
                2 => 98.0,
                1 => 145.0,
                _ => if has_burst { 260.0 * (0.55 + burst_ease * 0.65) } else { 170.0 },
            };
            let beam_alpha = match d {
                3 => 0.14 + (t * 4.0).sin().abs() * 0.08,
                2 => 0.22 + (t * 6.0).sin().abs() * 0.12,
                1 => 0.30 + (t * 9.0).sin().abs() * 0.16,
                _ => if has_burst { 0.42 * (1.0 - burst_p * 0.3) } else { 0.40 },
            };
            for i in 0..beam_count {
                let spread = if beam_count == 1 {
                    0.0
                } else {
                    (i as f32 / (beam_count - 1) as f32) * 2.0 - 1.0
                };
                let angle = -std::f32::consts::FRAC_PI_2 + spread * 0.88 + (t * 0.8 + i as f32).sin() * 0.04;
                let half_ang = if has_burst { 0.095 } else { 0.065 };
                let origin = Point::new(cx + shake_x + spread * (box_w * 0.22), seam_y);
                let p1 = Point::new(
                    origin.x + (angle - half_ang).cos() * beam_len,
                    origin.y + (angle - half_ang).sin() * beam_len,
                );
                let p2 = Point::new(
                    origin.x + (angle + half_ang).cos() * beam_len,
                    origin.y + (angle + half_ang).sin() * beam_len,
                );
                let mut ray = canvas::path::Builder::new();
                ray.move_to(origin);
                ray.line_to(p1);
                ray.line_to(p2);
                ray.close();
                let col = if i % 2 == 0 { gold_bright } else { theme::accent() };
                frame.fill(&ray.build(), theme::with_alpha(col, beam_alpha));
            }
        }

        // 6. Box Body (with curved bulging seams on Days 2, 1 & Day 0 pre-burst!)
        let bulge = match d {
            5 | 4 => 0.0f32,
            3 => 3.5 * scale,
            2 => (9.0 + (t * 6.0).sin().abs() * 4.0) * scale,
            1 => (14.0 + (t * 9.0).sin().abs() * 6.0) * scale,
            _ => {
                if !has_burst {
                    (18.0 + (self.tick as f32 / 26.0) * 10.0) * scale
                } else {
                    (6.0 * (1.0 - burst_ease)) * scale
                }
            }
        };

        let paper_base = theme::lerp_color(theme::accent(), theme::blue(), 0.28);
        let paper_shadow = theme::lerp_color(paper_base, theme::base(), 0.32);
        let paper_highlight = theme::lerp_color(paper_base, theme::text(), 0.22);

        let mut body_path = canvas::path::Builder::new();
        body_path.move_to(Point::new(bx, by));
        body_path.line_to(Point::new(bx + box_w, by));
        body_path.quadratic_curve_to(
            Point::new(bx + box_w + bulge, by + box_h * 0.5),
            Point::new(bx + box_w, by + box_h),
        );
        body_path.quadratic_curve_to(
            Point::new(bx + box_w * 0.5, by + box_h + bulge * 0.35),
            Point::new(bx, by + box_h),
        );
        body_path.quadratic_curve_to(
            Point::new(bx - bulge, by + box_h * 0.5),
            Point::new(bx, by),
        );
        body_path.close();
        let body_built = body_path.build();
        frame.fill(&body_built, paper_base);

        // Right-side 3D shading facet
        let mut shade = canvas::path::Builder::new();
        shade.move_to(Point::new(bx + box_w * 0.72, by));
        shade.line_to(Point::new(bx + box_w, by));
        shade.quadratic_curve_to(
            Point::new(bx + box_w + bulge, by + box_h * 0.5),
            Point::new(bx + box_w, by + box_h),
        );
        shade.line_to(Point::new(bx + box_w * 0.72, by + box_h));
        shade.close();
        frame.fill(&shade.build(), theme::with_alpha(paper_shadow, 0.52));

        // Subtle wrapping-paper diagonal sheen lines
        for stripe in 0..4 {
            let sx0 = bx + (stripe as f32 + 0.5) * (box_w * 0.22);
            let mut sb = canvas::path::Builder::new();
            sb.move_to(Point::new(sx0, by + 4.0));
            sb.line_to(Point::new((sx0 + box_h * 0.45).min(bx + box_w - 4.0), by + box_h - 4.0));
            frame.stroke(
                &sb.build(),
                Stroke::default()
                    .with_color(theme::with_alpha(paper_highlight, 0.22))
                    .with_width(6.0 * scale.clamp(0.6, 1.1)),
            );
        }

        // Crisp box outline
        frame.stroke(
            &body_built,
            Stroke::default()
                .with_color(theme::with_alpha(paper_highlight, 0.65))
                .with_width(1.8),
        );

        // Torn glowing wrapping corner on Days 2, 1 & Day 0!
        if d <= 2 {
            let tear = match d {
                2 => 18.0 * scale,
                1 => 26.0 * scale,
                _ => 30.0 * scale,
            };
            let cx_r = bx + box_w;
            let cy_t = by;
            let mut glow_tri = canvas::path::Builder::new();
            glow_tri.move_to(Point::new(cx_r - tear, cy_t));
            glow_tri.line_to(Point::new(cx_r, cy_t));
            glow_tri.line_to(Point::new(cx_r, cy_t + tear));
            glow_tri.close();
            frame.fill(&glow_tri.build(), gold_bright);

            // Curled-back paper flap
            let mut flap = canvas::path::Builder::new();
            flap.move_to(Point::new(cx_r - tear, cy_t));
            flap.line_to(Point::new(cx_r, cy_t + tear));
            flap.line_to(Point::new(cx_r - tear * 0.85, cy_t + tear * 0.92));
            flap.close();
            frame.fill(&flap.build(), paper_highlight);
        }

        // Vertical & Horizontal Satin Ribbons on Box Body
        let rib_w = (20.0 * scale).clamp(11.0, 26.0);
        let v_x = bx + (box_w - rib_w) * 0.5;
        let ribbon_alpha = if has_burst { (1.0 - burst_ease * 0.65).max(0.35) } else { 1.0 };
        frame.fill_rectangle(
            Point::new(v_x, by),
            Size::new(rib_w, box_h),
            theme::with_alpha(gold, ribbon_alpha),
        );
        frame.fill_rectangle(
            Point::new(v_x + rib_w * 0.22, by),
            Size::new(rib_w * 0.24, box_h),
            theme::with_alpha(gold_bright, 0.55 * ribbon_alpha),
        );
        // Horizontal ribbon band across the middle
        let h_y = by + (box_h - rib_w * 0.82) * 0.5;
        frame.fill_rectangle(
            Point::new(bx, h_y),
            Size::new(box_w, rib_w * 0.82),
            theme::with_alpha(gold, 0.92 * ribbon_alpha),
        );
        frame.fill_rectangle(
            Point::new(bx, h_y + rib_w * 0.16),
            Size::new(box_w, rib_w * 0.2),
            theme::with_alpha(gold_bright, 0.45 * ribbon_alpha),
        );

        // Glowing interior seam right at the top lip of the box (Days 3..0)
        if d <= 3 {
            let seam_h = match d {
                3 => 4.0,
                2 => 7.0,
                1 => 11.0,
                _ => if has_burst { 18.0 } else { 13.0 },
            };
            frame.fill_rectangle(
                Point::new(bx + 3.0, by - seam_h * 0.5),
                Size::new(box_w - 6.0, seam_h),
                theme::with_alpha(gold_bright, if d <= 1 { 0.92 } else { 0.65 }),
            );
        }

        // 7. Box Lid + Twin Looped Satin Bow (Hovers on Days 3-1, Blasts Off on Day 0!)
        let lid_w = box_w + 16.0 * scale;
        let lid_h = 26.0 * scale;
        let (lid_dx, lid_lift, lid_tilt) = match d {
            5 => (0.0f32, 0.0f32, 0.0f32),
            4 => (0.0, ((t * 3.0).sin().abs()) * 2.5, (t * 3.0).sin() * 0.025),
            3 => (0.0, 6.0 + ((t * 5.0).sin().abs()) * 5.5, (t * 5.0).sin() * 0.05),
            2 => ((t * 10.0).sin() * 3.0, 12.0 + ((t * 7.5).sin().abs()) * 9.0, (t * 7.5).sin() * 0.09),
            1 => ((t * 15.0).sin() * 5.0, 19.0 + ((t * 10.0).sin().abs()) * 12.0, (t * 10.0).sin() * 0.14),
            _ => {
                if !has_burst {
                    let ramp = (self.tick as f32 / 26.0).clamp(0.0, 1.0);
                    (
                        (t * 28.0).sin() * 7.0,
                        18.0 + ramp * 16.0,
                        (t * 22.0).sin() * 0.16,
                    )
                } else {
                    (
                        burst_ease * 135.0,
                        28.0 + burst_ease * 290.0,
                        burst_ease * 1.45,
                    )
                }
            }
        };
        let lid_alpha = if has_burst { (1.0 - burst_p * 1.15).clamp(0.0, 1.0) } else { 1.0 };

        if lid_alpha > 0.02 {
            let lid_cx = cx + shake_x + lid_dx;
            let lid_cy = by - lid_h * 0.42 - lid_lift;
            let cos_a = lid_tilt.cos();
            let sin_a = lid_tilt.sin();
            let rot = |lx: f32, ly: f32| -> Point {
                Point::new(
                    lid_cx + lx * cos_a - ly * sin_a,
                    lid_cy + lx * sin_a + ly * cos_a,
                )
            };

            let hw = lid_w * 0.5;
            let hh = lid_h * 0.5;
            let mut lid_p = canvas::path::Builder::new();
            lid_p.move_to(rot(-hw, -hh));
            lid_p.line_to(rot(hw, -hh));
            lid_p.line_to(rot(hw, hh));
            lid_p.line_to(rot(-hw, hh));
            lid_p.close();
            let lid_built = lid_p.build();
            frame.fill(&lid_built, theme::with_alpha(paper_highlight, lid_alpha));
            frame.stroke(
                &lid_built,
                Stroke::default()
                    .with_color(theme::with_alpha(theme::text(), 0.28 * lid_alpha))
                    .with_width(1.6),
            );

            // Lid center ribbon stripe
            let rhw = rib_w * 0.5;
            let mut lr = canvas::path::Builder::new();
            lr.move_to(rot(-rhw, -hh));
            lr.line_to(rot(rhw, -hh));
            lr.line_to(rot(rhw, hh));
            lr.line_to(rot(-rhw, hh));
            lr.close();
            frame.fill(&lr.build(), theme::with_alpha(gold, lid_alpha));

            // Twin Satin Bow Loops sitting atop the lid (loosen slightly on Days 3-1!)
            let loosen = match d {
                5 | 4 => 0.0f32,
                3 => 4.0 * scale,
                2 => 9.0 * scale,
                _ => 14.0 * scale,
            };
            let bow_w = 34.0 * scale + loosen * 0.5;
            let bow_h = 24.0 * scale + loosen * 0.25;
            let bow_y = -hh - 2.0;

            for side in [-1.0f32, 1.0f32] {
                let mut loop_p = canvas::path::Builder::new();
                loop_p.move_to(rot(0.0, bow_y));
                loop_p.quadratic_curve_to(
                    rot(side * bow_w * 0.95, bow_y - bow_h * 1.45),
                    rot(side * bow_w, bow_y - bow_h * 0.32),
                );
                loop_p.quadratic_curve_to(
                    rot(side * bow_w * 0.72, bow_y + 4.0),
                    rot(0.0, bow_y),
                );
                loop_p.close();
                let loop_built = loop_p.build();
                frame.fill(&loop_built, theme::with_alpha(gold, lid_alpha));
                frame.stroke(
                    &loop_built,
                    Stroke::default()
                        .with_color(theme::with_alpha(gold_bright, 0.75 * lid_alpha))
                        .with_width(1.5),
                );

                // Fluttering ribbon tail
                let flutter = (t * 6.0 + side).sin() * (2.0 + loosen * 0.45);
                let mut tail = canvas::path::Builder::new();
                tail.move_to(rot(side * 4.0, bow_y));
                tail.quadratic_curve_to(
                    rot(side * (16.0 * scale + loosen), bow_y - 4.0 + flutter),
                    rot(side * (28.0 * scale + loosen * 1.3), bow_y + 12.0 * scale + flutter),
                );
                frame.stroke(
                    &tail.build(),
                    Stroke::default()
                        .with_color(theme::with_alpha(gold_dark, 0.9 * lid_alpha))
                        .with_width((4.5 * scale).clamp(2.5, 6.0)),
                );
            }

            // Center bow knot
            frame.fill(
                &Path::circle(rot(0.0, bow_y - 2.0), (8.0 * scale).clamp(5.0, 11.0)),
                theme::with_alpha(gold_bright, lid_alpha),
            );
        }

        // 8. Rising Sparkles & Escaping Magic Motes (Days 4..1)
        let spark_count = match d {
            5 => 4usize,
            4 => 10,
            3 => 18,
            2 => 28,
            1 => 40,
            _ => 0,
        };
        for i in 0..spark_count {
            let f = i as f32;
            let phase = (t * (0.35 + (i % 4) as f32 * 0.1) + f * 0.173) % 1.0;
            let spread_x = ((f * 2.39996).sin()) * (box_w * 0.65 + phase * 42.0);
            let px = cx + shake_x + spread_x;
            let py = seam_y - phase * (80.0 + (6 - d.min(5)) as f32 * 26.0);
            let alpha = (1.0 - phase) * (0.35 + (6 - d.min(5)) as f32 * 0.11);
            let col = match i % 4 {
                0 => gold_bright,
                1 => theme::accent(),
                2 => theme::blue(),
                _ => theme::green(),
            };
            let r = (1.8 + (i % 3) as f32 * 1.1) * (1.0 - phase * 0.4);
            frame.fill(&Path::circle(Point::new(px, py), r * 2.1), theme::with_alpha(col, alpha * 0.25));
            frame.fill(&Path::circle(Point::new(px, py), r), theme::with_alpha(col, alpha));
        }

        // 9. Day 0 BURST-OPEN EXPLOSION: Shockwaves + 56 Confetti Ribbons + Rising Golden Emblem!
        if has_burst {
            let burst_origin = Point::new(cx, seam_y - 6.0);

            // Expanding golden shockwave rings
            for ring in 0..3 {
                let rp = (burst_p * 1.45 - ring as f32 * 0.16).clamp(0.0, 1.0);
                if rp > 0.0 {
                    let r = 20.0 + rp * (w.min(h) * 0.56);
                    let a = (1.0 - rp).powi(2) * 0.65;
                    let col = if ring == 0 { gold_bright } else if ring == 1 { theme::accent() } else { theme::blue() };
                    frame.stroke(
                        &Path::circle(burst_origin, r),
                        Stroke::default()
                            .with_color(theme::with_alpha(col, a))
                            .with_width(3.5 - ring as f32 * 0.8),
                    );
                }
            }

            // 56 celebratory confetti streamers & starburst sparks blasting out
            for i in 0..56 {
                let f = i as f32;
                let angle = -std::f32::consts::FRAC_PI_2 + ((f * 2.39996).sin()) * 1.45;
                let speed = 135.0 + (i % 7) as f32 * 44.0;
                let vx = angle.cos() * speed;
                let vy = angle.sin() * speed - 45.0;
                let px = burst_origin.x + vx * burst_ease;
                let py = burst_origin.y + vy * burst_ease + (burst_p * burst_p) * 165.0;
                let alpha = (1.0 - (burst_p - 0.55).max(0.0) * 2.0).clamp(0.0, 1.0);
                let col = match i % 5 {
                    0 => gold_bright,
                    1 => theme::accent(),
                    2 => theme::blue(),
                    3 => theme::green(),
                    _ => theme::red(),
                };
                let spin = burst_p * 8.0 + f;
                let len = 6.5 + (i % 3) as f32 * 2.5;
                let mut rib = canvas::path::Builder::new();
                rib.move_to(Point::new(px - spin.cos() * len, py - spin.sin() * len));
                rib.line_to(Point::new(px + spin.cos() * len, py + spin.sin() * len));
                frame.stroke(
                    &rib.build(),
                    Stroke::default()
                        .with_color(theme::with_alpha(col, alpha * 0.92))
                        .with_width(3.2),
                );
            }

            // Radiant golden star/emblem rising proudly out of the open box!
            let rise_y = seam_y - 10.0 - burst_ease * 92.0;
            let orb_c = Point::new(cx, rise_y);
            let orb_r = 26.0 * burst_ease;
            frame.fill(
                &Path::circle(orb_c, orb_r * 2.2),
                theme::with_alpha(gold_bright, 0.22 * burst_ease),
            );
            frame.fill(
                &Path::circle(orb_c, orb_r),
                theme::with_alpha(gold, 0.95 * burst_ease),
            );
            frame.stroke(
                &Path::circle(orb_c, orb_r * 1.32),
                Stroke::default()
                    .with_color(theme::with_alpha(gold_bright, 0.85 * burst_ease))
                    .with_width(2.2),
            );
            // 8-point starburst glint inside the rising emblem
            for r_idx in 0..8 {
                let a = (r_idx as f32 / 8.0) * std::f32::consts::TAU + t * 1.2;
                let len = if r_idx % 2 == 0 { orb_r * 1.55 } else { orb_r * 0.9 };
                let mut sb = canvas::path::Builder::new();
                sb.move_to(orb_c);
                sb.line_to(Point::new(orb_c.x + a.cos() * len, orb_c.y + a.sin() * len));
                frame.stroke(
                    &sb.build(),
                    Stroke::default()
                        .with_color(theme::with_alpha(theme::text(), 0.8 * burst_ease))
                        .with_width(2.0),
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

struct CountdownCalendarCanvas {
    days_remaining: u32,
}

impl canvas::Program<Message> for CountdownCalendarCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let d = self.days_remaining;

        let gap = 18.0f32;
        let card_w = ((w - 5.0 * gap - 8.0) / 6.0).clamp(84.0, 118.0);
        let card_h = (card_w * 1.37).min((h - 20.0).max(110.0));
        let total_w = 6.0 * card_w + 5.0 * gap;
        let start_x = ((w - total_w) * 0.5).max(4.0);
        let top_y = ((h - card_h) * 0.5 + 6.0).max(12.0);

        let gold = Color::from_rgb(0.90, 0.78, 0.56);
        let gold_bright = Color::from_rgb(0.98, 0.86, 0.52);
        let accent = theme::accent();
        let red_ink = theme::red();
        let red_core = Color::from_rgb(
            (red_ink.r * 0.78).clamp(0.0, 1.0),
            (red_ink.g * 0.55).clamp(0.0, 1.0),
            (red_ink.b * 0.62).clamp(0.0, 1.0),
        );
        let dark_ink = Color::from_rgb(0.14, 0.15, 0.20);
        let surface = theme::surface0();
        let base = theme::base();
        let text_col = theme::text();
        let subtext_col = theme::subtext();
        let overlay_col = theme::overlay0();

        let mix = |a: Color, b: Color, t: f32| Color::from_rgb(
            a.r + (b.r - a.r) * t,
            a.g + (b.g - a.g) * t,
            a.b + (b.b - a.b) * t,
        );

        let pages: [(u32, &str, &str); 6] = [
            (5, "DEC 27", "5 DAYS"),
            (4, "DEC 28", "4 DAYS"),
            (3, "DEC 29", "3 DAYS"),
            (2, "DEC 30", "2 DAYS"),
            (1, "DEC 31", "1 DAY"),
            (0, "JAN 1", "UNWRAP!"),
        ];

        // Normalized [0..1] cubic Bezier strokes for organic hand-drawn marker X's per day
        let marker_variants: [((f32, f32), (f32, f32), (f32, f32), (f32, f32), (f32, f32), (f32, f32), (f32, f32), (f32, f32)); 5] = [
            // Day 5
            ((0.15, 0.32), (0.36, 0.46), (0.61, 0.64), (0.86, 0.86), (0.85, 0.31), (0.66, 0.48), (0.39, 0.67), (0.14, 0.88)),
            // Day 4
            ((0.18, 0.30), (0.41, 0.47), (0.64, 0.67), (0.83, 0.89), (0.82, 0.33), (0.61, 0.49), (0.37, 0.65), (0.17, 0.85)),
            // Day 3
            ((0.14, 0.34), (0.38, 0.45), (0.62, 0.66), (0.85, 0.84), (0.84, 0.30), (0.65, 0.50), (0.40, 0.66), (0.16, 0.87)),
            // Day 2
            ((0.17, 0.31), (0.39, 0.49), (0.60, 0.64), (0.86, 0.87), (0.83, 0.32), (0.62, 0.47), (0.38, 0.68), (0.15, 0.85)),
            // Day 1
            ((0.15, 0.33), (0.37, 0.48), (0.63, 0.65), (0.84, 0.88), (0.86, 0.31), (0.64, 0.49), (0.36, 0.66), (0.16, 0.86)),
        ];

        let r = 9.0f32;
        let fold = (card_w * 0.135).clamp(11.0, 16.0);
        let header_h = (card_h * 0.225).clamp(28.0, 36.0);

        let build_page_path = |x: f32, y: f32, pw: f32, ph: f32, rad: f32, fl: f32| {
            Path::new(|b| {
                b.move_to(Point::new(x + rad, y));
                b.line_to(Point::new(x + pw - rad, y));
                b.quadratic_curve_to(Point::new(x + pw, y), Point::new(x + pw, y + rad));
                b.line_to(Point::new(x + pw, y + ph - fl));
                b.line_to(Point::new(x + pw - fl, y + ph));
                b.line_to(Point::new(x + rad, y + ph));
                b.quadratic_curve_to(Point::new(x, y + ph), Point::new(x, y + ph - rad));
                b.line_to(Point::new(x, y + rad));
                b.quadratic_curve_to(Point::new(x, y), Point::new(x + rad, y));
                b.close();
            })
        };

        let build_header_path = |x: f32, y: f32, pw: f32, hh: f32, rad: f32| {
            Path::new(|b| {
                b.move_to(Point::new(x + rad, y));
                b.line_to(Point::new(x + pw - rad, y));
                b.quadratic_curve_to(Point::new(x + pw, y), Point::new(x + pw, y + rad));
                b.line_to(Point::new(x + pw, y + hh));
                b.line_to(Point::new(x, y + hh));
                b.line_to(Point::new(x, y + rad));
                b.quadratic_curve_to(Point::new(x, y), Point::new(x + rad, y));
                b.close();
            })
        };

        for (idx, &(step_day, date_label, default_sub)) in pages.iter().enumerate() {
            let x = start_x + idx as f32 * (card_w + gap);
            let y = top_y;
            let is_current = step_day == d;
            let is_passed = step_day > d;
            let is_finale = step_day == 0;

            let (body_fill, header_fill, header_txt_col, num_col, sub_col, border_col, border_w, fold_fill, ring_col) =
                if is_current {
                    let active_hdr = if is_finale { gold_bright } else { accent };
                    let paper = Color::from_rgb(0.93, 0.96, 0.97);
                    (
                        paper,
                        active_hdr,
                        dark_ink,
                        dark_ink,
                        mix(active_hdr, dark_ink, 0.55),
                        active_hdr,
                        2.0f32,
                        mix(paper, active_hdr, 0.25),
                        text_col,
                    )
                } else if is_passed {
                    let dimmed_body = mix(base, surface, 0.55);
                    let dimmed_hdr = mix(surface, overlay_col, 0.22);
                    (
                        dimmed_body,
                        dimmed_hdr,
                        subtext_col,
                        overlay_col,
                        overlay_col,
                        mix(surface, overlay_col, 0.35),
                        1.1f32,
                        mix(base, dark_ink, 0.35),
                        overlay_col,
                    )
                } else if is_finale {
                    let fin_body = mix(base, surface, 0.65);
                    (
                        fin_body,
                        gold,
                        dark_ink,
                        gold,
                        gold,
                        theme::with_alpha(gold, 0.62),
                        1.4f32,
                        mix(base, dark_ink, 0.35),
                        text_col,
                    )
                } else {
                    let up_body = mix(base, surface, 0.85);
                    let up_hdr = mix(surface, overlay_col, 0.34);
                    (
                        up_body,
                        up_hdr,
                        text_col,
                        text_col,
                        overlay_col,
                        mix(surface, overlay_col, 0.45),
                        1.1f32,
                        mix(base, dark_ink, 0.30),
                        subtext_col,
                    )
                };

            // Subtle glow halo behind today's active page, or soft drop shadow on other pages
            if is_current {
                let glow_col = if is_finale { gold_bright } else { accent };
                for &(pad, alpha) in &[(7.0f32, 0.10f32), (4.0, 0.18), (2.0, 0.26)] {
                    let glow_path = build_page_path(
                        x - pad,
                        y - pad,
                        card_w + pad * 2.0,
                        card_h + pad * 2.0,
                        r + pad * 0.5,
                        fold + pad * 0.4,
                    );
                    frame.fill(&glow_path, theme::with_alpha(glow_col, alpha));
                }
            } else {
                let shadow_path = build_page_path(x, y + 4.0, card_w, card_h, r, fold);
                frame.fill(&shadow_path, Color::from_rgba(0.03, 0.04, 0.07, 0.38));
            }

            // Calendar page body
            let page_path = build_page_path(x, y, card_w, card_h, r, fold);
            frame.fill(&page_path, body_fill);

            // Top colored header strip
            let header_path = build_header_path(x, y, card_w, header_h, r);
            frame.fill(&header_path, header_fill);

            // Dashed tear-perforation line directly under header strip
            let perf_y = y + header_h + 1.0;
            let mut px = x + 6.0;
            while px < x + card_w - 8.0 {
                let seg = Path::line(Point::new(px, perf_y), Point::new((px + 3.0).min(x + card_w - 6.0), perf_y));
                frame.stroke(
                    &seg,
                    Stroke::default()
                        .with_color(Color::from_rgba(0.10, 0.11, 0.16, 0.30))
                        .with_width(1.0),
                );
                px += 6.0;
            }

            // Dog-ear folded corner triangle
            let dog_ear = Path::new(|b| {
                b.move_to(Point::new(x + card_w - fold, y + card_h));
                b.line_to(Point::new(x + card_w - fold, y + card_h - fold));
                b.line_to(Point::new(x + card_w, y + card_h - fold));
                b.close();
            });
            frame.fill(&dog_ear, fold_fill);
            let crease = Path::new(|b| {
                b.move_to(Point::new(x + card_w - fold, y + card_h));
                b.line_to(Point::new(x + card_w - fold, y + card_h - fold));
                b.line_to(Point::new(x + card_w, y + card_h - fold));
            });
            frame.stroke(
                &crease,
                Stroke::default()
                    .with_color(theme::with_alpha(border_col, 0.72))
                    .with_width(0.9),
            );

            // Crisp page border
            frame.stroke(
                &page_path,
                Stroke::default().with_color(border_col).with_width(border_w),
            );

            // Dual binder punch holes + protruding metal spiral rings
            let ring_inset = card_w * 0.24;
            for &rx in &[x + ring_inset, x + card_w - ring_inset] {
                let hole_y = y + 10.5;
                frame.fill(
                    &Path::circle(Point::new(rx, hole_y), 4.0),
                    Color::from_rgba(0.10, 0.11, 0.16, 0.68),
                );
                let ring_w = 5.0;
                let ring_h = 19.0;
                let ring_x = rx - ring_w * 0.5;
                let ring_y = y - 8.5;
                let ring_r = 2.5;
                let ring_path = Path::new(|b| {
                    b.move_to(Point::new(ring_x + ring_r, ring_y));
                    b.line_to(Point::new(ring_x + ring_w - ring_r, ring_y));
                    b.quadratic_curve_to(Point::new(ring_x + ring_w, ring_y), Point::new(ring_x + ring_w, ring_y + ring_r));
                    b.line_to(Point::new(ring_x + ring_w, ring_y + ring_h - ring_r));
                    b.quadratic_curve_to(Point::new(ring_x + ring_w, ring_y + ring_h), Point::new(ring_x + ring_w - ring_r, ring_y + ring_h));
                    b.line_to(Point::new(ring_x + ring_r, ring_y + ring_h));
                    b.quadratic_curve_to(Point::new(ring_x, ring_y + ring_h), Point::new(ring_x, ring_y + ring_h - ring_r));
                    b.line_to(Point::new(ring_x, ring_y + ring_r));
                    b.quadratic_curve_to(Point::new(ring_x, ring_y), Point::new(ring_x + ring_r, ring_y));
                    b.close();
                });
                frame.fill(&ring_path, ring_col);
                frame.stroke(
                    &ring_path,
                    Stroke::default()
                        .with_color(Color::from_rgba(0.10, 0.11, 0.16, 0.85))
                        .with_width(1.0),
                );
            }

            // Date label inside top header strip ("DEC 27" .. "JAN 1")
            frame.fill_text(canvas::Text {
                content: date_label.to_string(),
                position: Point::new(x + card_w * 0.5, y + header_h - 10.5),
                color: header_txt_col,
                size: iced::Pixels(10.5),
                font: icons::ui_font_bold(),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });

            // Center artwork: crisp vector gold crown for JAN 1, bold countdown numeral for 5..1
            let center_y = y + header_h + (card_h - header_h) * 0.44;
            if is_finale {
                let cw = (card_w * 0.37).clamp(32.0, 44.0);
                let ch = cw * 0.68;
                let cx = x + card_w * 0.5;
                let top = center_y - ch * 0.55;
                let left = cx - cw * 0.5;
                let crown_fill = if is_current { dark_ink } else { gold };
                let crown_accent = if is_current { gold_bright } else { Color::from_rgb(0.95, 0.84, 0.80) };

                let crown_body = Path::new(|b| {
                    b.move_to(Point::new(left + cw * 0.09, top + ch));
                    b.line_to(Point::new(left, top + ch * 0.24));
                    b.line_to(Point::new(left + cw * 0.30, top + ch * 0.58));
                    b.line_to(Point::new(cx, top + ch * 0.08));
                    b.line_to(Point::new(left + cw * 0.70, top + ch * 0.58));
                    b.line_to(Point::new(left + cw, top + ch * 0.24));
                    b.line_to(Point::new(left + cw * 0.91, top + ch));
                    b.close();
                });
                frame.fill(&crown_body, crown_fill);
                frame.stroke(
                    &crown_body,
                    Stroke::default()
                        .with_color(if is_current { gold } else { Color::from_rgb(0.94, 0.62, 0.46) })
                        .with_width(1.3),
                );
                // Crown base band
                frame.fill_rectangle(
                    Point::new(left + cw * 0.09, top + ch + 3.0),
                    Size::new(cw * 0.82, 4.2),
                    crown_fill,
                );
                // Three jewel tips
                frame.fill(&Path::circle(Point::new(left, top + ch * 0.22), 2.5), crown_accent);
                frame.fill(&Path::circle(Point::new(cx, top + ch * 0.06), 3.0), crown_accent);
                frame.fill(&Path::circle(Point::new(left + cw, top + ch * 0.22), 2.5), crown_accent);
            } else {
                frame.fill_text(canvas::Text {
                    content: step_day.to_string(),
                    position: Point::new(x + card_w * 0.5, center_y),
                    color: num_col,
                    size: iced::Pixels((card_h * 0.33).clamp(38.0, 54.0)),
                    font: icons::ui_font_bold(),
                    horizontal_alignment: iced::alignment::Horizontal::Center,
                    vertical_alignment: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }

            // Bottom page caption ("DONE", "TODAY" pill, "2 DAYS", "UNWRAP!")
            let sub_y = y + card_h - 19.0;
            let sub_label = if is_current {
                if is_finale { "IT'S HERE!" } else { "TODAY" }
            } else if is_passed {
                "DONE"
            } else {
                default_sub
            };

            if is_current {
                let pill_w = if is_finale { 72.0 } else { 54.0 };
                let pill_h = 17.0;
                let pill_x = x + (card_w - pill_w) * 0.5;
                let pill_y = sub_y - pill_h * 0.5;
                let pill_bg = if is_finale {
                    theme::with_alpha(gold, 0.32)
                } else {
                    theme::with_alpha(accent, 0.28)
                };
                frame.fill_rectangle(Point::new(pill_x, pill_y), Size::new(pill_w, pill_h), pill_bg);
            }

            frame.fill_text(canvas::Text {
                content: sub_label.to_string(),
                position: Point::new(x + card_w * 0.5, sub_y),
                color: sub_col,
                size: iced::Pixels(9.5),
                font: icons::ui_font_bold(),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });

            // Hand-drawn felt-tip marker ("texter") crimson X across every crossed-off past day
            if is_passed && idx < marker_variants.len() {
                let (a0, a1, a2, a3, b0, b1, b2, b3) = marker_variants[idx];
                let pt = |(nx, ny): (f32, f32)| Point::new(x + nx * card_w, y + ny * card_h);

                let stroke_one = Path::new(|b| {
                    b.move_to(pt(a0));
                    b.bezier_curve_to(pt(a1), pt(a2), pt(a3));
                });
                let stroke_two = Path::new(|b| {
                    b.move_to(pt(b0));
                    b.bezier_curve_to(pt(b1), pt(b2), pt(b3));
                });

                let outer_w = (card_w * 0.095).clamp(8.5, 11.5);
                let core_w = outer_w * 0.56;

                for stroke_path in [&stroke_one, &stroke_two] {
                    frame.stroke(
                        stroke_path,
                        Stroke::default()
                            .with_color(theme::with_alpha(red_ink, 0.82))
                            .with_width(outer_w)
                            .with_line_cap(iced::widget::canvas::LineCap::Round),
                    );
                    frame.stroke(
                        stroke_path,
                        Stroke::default()
                            .with_color(theme::with_alpha(red_core, 0.55))
                            .with_width(core_w)
                            .with_line_cap(iced::widget::canvas::LineCap::Round),
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Full-stage overlay for the 5-Day Pre-Wrapped Present Countdown & New Year's Burst-Open Unboxing!
pub fn view_countdown(state: &AppState) -> Element<'_, Message> {
    let cd = match &state.show_wrapped_countdown {
        Some(c) => c,
        None => return Space::with_width(0).into(),
    };

    let d = cd.days_remaining;
    let gold = Color::from_rgb(0.98, 0.80, 0.28);
    let badge_col = if d <= 1 { gold } else { theme::accent() };

    let badge_label = match d {
        0 => "IT'S HERE!".to_string(),
        1 => "1 DAY TO GO!".to_string(),
        n => format!("{n} DAYS TO GO"),
    };

    let (headline, subtitle): (String, Option<String>) = if d == 0 {
        if cd.tick < 26 {
            (
                "Hold on... it's bursting open!".to_string(),
                Some(format!(
                    "Your {} listening year is ready to unwrap...",
                    cd.target_year
                )),
            )
        } else {
            (
                format!("omaTUNES Wrapped {} is here!", cd.target_year),
                Some("Unwrapping your year in music...".to_string()),
            )
        }
    } else if cd.is_first_popup || d == 5 {
        let day_word = match d {
            5 => "Five days to go...",
            4 => "Four days to go...",
            3 => "Three days to go...",
            2 => "Two days to go...",
            _ => "One day to go...",
        };
        (
            "Christmas may be over, but the best present is still to come...".to_string(),
            Some(day_word.to_string()),
        )
    } else {
        match d {
            4 => (
                "Four days to go — something musical is stirring inside.".to_string(),
                None,
            ),
            3 => (
                "Three days to go — the ribbon is already starting to loosen.".to_string(),
                None,
            ),
            2 => (
                format!(
                    "Two days to go — the wrapping paper can barely hold your {}.",
                    cd.target_year
                ),
                None,
            ),
            _ => (
                "Tonight at midnight, the ribbon comes off!".to_string(),
                Some(format!(
                    "One day to go — get ready to unwrap your entire {} in music.",
                    cd.target_year
                )),
            ),
        }
    };

    // 6 tear-off wall calendar pages: DEC 27 (5) .. DEC 31 (1) + JAN 1 (Crown),
    // with hand-drawn felt-tip marker ("texter") X's crossing off past days.
    let step_strip = Canvas::new(CountdownCalendarCanvas { days_remaining: d })
        .width(Length::Fill)
        .height(Length::Fixed(186.0));

    let close_btn = button(
        text(icons::ICON_TIMES)
            .font(icons::NERD_FONT_MONO)
            .size(16),
    )
    .on_press(Message::CloseWrappedCountdown)
    .padding([6, 10])
    .style(|_, status| {
        let hovered = matches!(
            status,
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
        );
        iced::widget::button::Style {
            background: if hovered {
                Some(iced::Background::Color(theme::surface0()))
            } else {
                None
            },
            text_color: if hovered { theme::accent() } else { theme::subtext() },
            border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    });

    let header = row![
        row![
            text(if d == 0 { icons::ICON_CROWN } else { icons::ICON_GIFT })
                .font(icons::NERD_FONT_MONO)
                .size(16)
                .color(badge_col),
            Space::with_width(8),
            text(if d == 0 {
                format!("omaTUNES WRAPPED  ·  {}", cd.target_year)
            } else {
                format!("SOMETHING SPECIAL  ·  {}", cd.target_year)
            })
            .size(13)
            .font(icons::ui_font_bold())
            .color(badge_col),
        ]
        .align_y(Alignment::Center),
        Space::with_width(Length::Fill),
        icon_pill_badge(
            if d == 0 { icons::ICON_CROWN } else { icons::ICON_GIFT },
            badge_label,
            badge_col,
        ),
        Space::with_width(8),
        close_btn,
    ]
    .align_y(Alignment::Center);

    let footer: Element<'_, Message> = if d == 0 {
        row![
            Space::with_width(Length::Fill),
            text("Auto-opening omaTUNES Wrapped...")
                .size(12)
                .font(icons::ui_font())
                .color(theme::subtext()),
            Space::with_width(Length::Fill),
        ]
        .align_y(Alignment::Center)
        .into()
    } else {
        let sim_hint: Element<'_, Message> = if cd.sim_mode {
            let next_label = if d == 1 {
                "Simulation: clicking Done jumps to Jan 1 & bursts open!".to_string()
            } else {
                format!("Simulation: clicking Done advances to {} days to go", d - 1)
            };
            text(next_label)
                .size(11)
                .font(icons::ui_font())
                .color(theme::subtext())
                .into()
        } else {
            text("Check the corner button each day as New Year's Day approaches")
                .size(11)
                .font(icons::ui_font())
                .color(theme::overlay0())
                .into()
        };

        row![
            sim_hint,
            Space::with_width(Length::Fill),
            primary_icon_button(
                Some(icons::ICON_CHECK),
                "Done".to_string(),
                None,
                Message::CloseWrappedCountdown,
            ),
        ]
        .align_y(Alignment::Center)
        .into()
    };

    let mut text_block = column![text(headline)
        .size(if subtitle.is_some() { 24 } else { 22 })
        .font(icons::ui_font_bold())
        .color(theme::text())
        .align_x(iced::alignment::Horizontal::Center)]
    .align_x(Alignment::Center)
    .width(Length::Fill);

    if let Some(sub) = subtitle {
        text_block = text_block.push(Space::with_height(6)).push(
            text(sub)
                .size(14)
                .font(icons::ui_font())
                .color(if d <= 1 { gold } else { theme::subtext() })
                .align_x(iced::alignment::Horizontal::Center),
        );
    }

    let stage_card = container(
        column![
            header,
            Space::with_height(10),
            Canvas::new(CountdownGiftCanvas {
                days_remaining: d,
                tick: cd.tick,
            })
            .width(Length::Fill)
            .height(Length::Fill),
            Space::with_height(6),
            text_block,
            Space::with_height(16),
            step_strip,
            Space::with_height(16),
            footer,
        ]
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fixed(860.0))
    .height(Length::Fixed(610.0))
    .padding(24)
    .style(move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::base())),
        border: iced::Border {
            color: theme::with_alpha(badge_col, 0.55),
            width: 1.5,
            radius: 8.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.65),
            offset: [0.0, 12.0].into(),
            blur_radius: 32.0,
        },
        ..Default::default()
    });

    mouse_area(
        container(stage_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    0.04, 0.05, 0.08, 0.80,
                ))),
                ..Default::default()
            }),
    )
    .on_press(Message::Noop)
    .into()
}
