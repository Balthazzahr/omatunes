use std::path::Path;
use std::time::Duration;

use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path as CanvasPath, Stroke};
use iced::widget::{button, column, container, image, mouse_area, row, scrollable, slider, stack, text, tooltip, vertical_slider, Space};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Size};
use lofty::prelude::AudioFile;
use lofty::probe::Probe;

use crate::app::{AppState, Message};
use crate::audio::PlaybackState;
use crate::library::models::Track;
use crate::ui::{icons, theme};

// ── Cover Palette Extraction (Album-Art-Interactive Colors & Corner Contrast) ──

#[derive(Debug, Clone, Copy)]
pub struct CoverPalette {
    pub primary: Color,
    pub secondary: Color,
    pub highlight: Color,
    pub is_overall_light: bool,
    pub top_left_light: bool,
    pub top_right_light: bool,
    pub bottom_right_light: bool,
}

impl Default for CoverPalette {
    fn default() -> Self {
        let a = theme::accent();
        Self {
            primary: a,
            secondary: theme::blue(),
            highlight: Color::from_rgb(
                (a.r * 0.65 + 0.35).min(1.0),
                (a.g * 0.65 + 0.35).min(1.0),
                (a.b * 0.65 + 0.35).min(1.0),
            ),
            is_overall_light: false,
            top_left_light: false,
            top_right_light: false,
            bottom_right_light: false,
        }
    }
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-5 {
        0.0
    } else if (max - r).abs() < 1e-5 {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if (max - g).abs() < 1e-5 {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    let s = if max < 1e-5 { 0.0 } else { d / max };
    (h, s, max)
}

fn boost_visibility(col: Color, overall_light: bool) -> Color {
    let luma = 0.2126 * col.r + 0.7152 * col.g + 0.0722 * col.b;
    if overall_light {
        // On bright/white covers, pull pale colors deeper so overlays stay vivid & readable
        if luma > 0.68 {
            Color::from_rgb(col.r * 0.45, col.g * 0.45, col.b * 0.48)
        } else {
            col
        }
    } else {
        // On dark covers, lift murky shadow pigments so overlays glow crisply
        if luma < 0.32 {
            Color::from_rgb(
                (col.r + 0.38).min(1.0),
                (col.g + 0.38).min(1.0),
                (col.b + 0.42).min(1.0),
            )
        } else {
            col
        }
    }
}

/// Fast single-pass extraction of the cover's dominant harmonic colors and corner
/// luminance flags. Runs once per track change inside `CoverCache` (< 1 ms).
pub fn extract_cover_palette(bytes: &[u8]) -> CoverPalette {
    let Ok(img) = ::image::load_from_memory(bytes) else {
        return CoverPalette::default();
    };
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    if w == 0 || h == 0 {
        return CoverPalette::default();
    }

    let avg_luma = |x0: u32, x1: u32, y0: u32, y1: u32| -> f32 {
        let step_x = ((x1 - x0) / 8).max(1);
        let step_y = ((y1 - y0) / 8).max(1);
        let mut sum = 0.0f32;
        let mut count = 0u32;
        let mut y = y0;
        while y < y1 {
            let mut x = x0;
            while x < x1 {
                let p = rgb.get_pixel(x, y).0;
                let luma = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0;
                sum += luma;
                count += 1;
                x += step_x;
            }
            y += step_y;
        }
        if count == 0 { 0.0 } else { sum / count as f32 }
    };

    let lx1 = (w / 5).max(1);
    let rx0 = (w * 4) / 5;
    let ty1 = (h / 5).max(1);
    let by0 = (h * 4) / 5;

    let top_left_light = avg_luma(0, lx1, 0, ty1) > 0.52;
    let top_right_light = avg_luma(rx0, w, 0, ty1) > 0.52;
    let bottom_right_light = avg_luma(rx0, w, by0, h) > 0.52;
    let overall_luma = avg_luma(0, w, 0, h);
    let is_overall_light = overall_luma > 0.58;

    // 12 hue buckets weighted by saturation so vivid album pigments (e.g. pink & blue) win over neutral borders
    let mut buckets = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 12]; // (weight, r_sum, g_sum, b_sum)
    let step_x = (w / 32).max(1);
    let step_y = (h / 32).max(1);
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = rgb.get_pixel(x, y).0;
            let r = p[0] as f32 / 255.0;
            let g = p[1] as f32 / 255.0;
            let b = p[2] as f32 / 255.0;
            let (hue, sat, val) = rgb_to_hsv(r, g, b);
            if sat > 0.14 && val > 0.10 && val < 0.98 {
                let bi = ((hue / 30.0) as usize) % 12;
                let weight = sat * sat * (0.35 + 0.65 * val);
                buckets[bi].0 += weight;
                buckets[bi].1 += r * weight;
                buckets[bi].2 += g * weight;
                buckets[bi].3 += b * weight;
            }
            x += step_x;
        }
        y += step_y;
    }

    let mut ranked: Vec<(usize, f32)> = buckets
        .iter()
        .enumerate()
        .filter(|(_, b)| b.0 > 0.25)
        .map(|(i, b)| (i, b.0))
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let bucket_color = |idx: usize| -> Color {
        let (wt, rs, gs, bs) = buckets[idx];
        Color::from_rgb(
            (rs / wt).clamp(0.0, 1.0),
            (gs / wt).clamp(0.0, 1.0),
            (bs / wt).clamp(0.0, 1.0),
        )
    };

    let (primary, secondary) = if let Some(&(first_idx, _)) = ranked.first() {
        let c1 = boost_visibility(bucket_color(first_idx), is_overall_light);
        // Pick a second color at least 2 hue buckets away for vibrant contrast
        let second_idx = ranked
            .iter()
            .skip(1)
            .find(|&&(i, _)| {
                let diff = (i as isize - first_idx as isize).abs();
                diff.min(12 - diff) >= 2
            })
            .or_else(|| ranked.get(1))
            .map(|&(i, _)| i);
        let c2 = match second_idx {
            Some(si) => boost_visibility(bucket_color(si), is_overall_light),
            None => {
                // Harmonious shifted counterpart when artwork is single-hue
                Color::from_rgb(
                    (c1.b * 0.7 + c1.r * 0.3).clamp(0.0, 1.0),
                    (c1.r * 0.4 + c1.g * 0.6).clamp(0.0, 1.0),
                    (c1.g * 0.6 + c1.b * 0.4).clamp(0.0, 1.0),
                )
            }
        };
        (c1, c2)
    } else if is_overall_light {
        // Clean monochrome / bright white cover (e.g., pencil sketch art): crisp dark charcoal & warm slate
        (
            Color::from_rgb(0.18, 0.20, 0.27),
            Color::from_rgb(0.36, 0.42, 0.52),
        )
    } else {
        // Dark monochrome cover: blend active theme accent & crisp silver-white
        (theme::accent(), Color::from_rgb(0.84, 0.87, 0.94))
    };

    let highlight = if is_overall_light {
        Color::from_rgb(
            (primary.r * 0.72 + secondary.r * 0.28).clamp(0.0, 1.0),
            (primary.g * 0.72 + secondary.g * 0.28).clamp(0.0, 1.0),
            (primary.b * 0.72 + secondary.b * 0.28).clamp(0.0, 1.0),
        )
    } else {
        Color::from_rgb(
            (primary.r * 0.55 + 0.45).min(1.0),
            (primary.g * 0.55 + 0.45).min(1.0),
            (primary.b * 0.55 + 0.45).min(1.0),
        )
    };

    CoverPalette {
        primary,
        secondary,
        highlight,
        is_overall_light,
        top_left_light,
        top_right_light,
        bottom_right_light,
    }
}

// ── Offline Audio Technical Info (for Back-of-Sleeve Liner Notes) ──────────────

#[derive(Debug, Clone)]
pub struct AudioTechInfo {
    pub format: String,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
}

impl AudioTechInfo {
    pub fn summary(&self) -> String {
        let mut parts = vec![self.format.clone()];
        if let Some(bd) = self.bit_depth {
            if let Some(sr) = self.sample_rate_hz {
                let khz = sr as f32 / 1000.0;
                if (khz - khz.round()).abs() < 0.05 {
                    parts.push(format!("{bd}-bit / {:.0} kHz", khz));
                } else {
                    parts.push(format!("{bd}-bit / {:.1} kHz", khz));
                }
            } else {
                parts.push(format!("{bd}-bit"));
            }
        } else {
            if let Some(br) = self.bitrate_kbps {
                if br > 0 {
                    parts.push(format!("{br} kbps"));
                }
            }
            if let Some(sr) = self.sample_rate_hz {
                let khz = sr as f32 / 1000.0;
                if (khz - khz.round()).abs() < 0.05 {
                    parts.push(format!("{:.0} kHz", khz));
                } else {
                    parts.push(format!("{:.1} kHz", khz));
                }
            }
        }
        if let Some(ch) = self.channels {
            match ch {
                1 => parts.push("Mono".to_string()),
                2 => parts.push("Stereo".to_string()),
                n => parts.push(format!("{n}ch")),
            }
        }
        parts.join(" · ")
    }
}

pub fn read_audio_tech_info(path: &Path) -> Option<AudioTechInfo> {
    let format = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| "AUDIO".to_string());
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let props = tagged.properties();
    Some(AudioTechInfo {
        format,
        bitrate_kbps: props.audio_bitrate(),
        sample_rate_hz: props.sample_rate(),
        bit_depth: props.bit_depth(),
        channels: props.channels(),
    })
}

// ── Mini Player Visualizer Modes & Runtime State ───────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiniVisualizerMode {
    /// Mode 1: Translucent bottom-anchored spectrograph bars tinted with the album cover's pigments.
    Bars,
    /// Mode 2: Perimeter radial frequency halo & beat-reactive edge bloom framing the artwork cleanly.
    Aura,
    /// Mode 3: Real-time radial liquid pixel-displacement water ripples across the album cover.
    Ripples,
    /// Mode 4: Left-to-right glowing audio waveform that physically tears & warps the album art pixels.
    WaveTear,
}

impl MiniVisualizerMode {
    pub fn next(current: Option<Self>) -> Option<Self> {
        match current {
            None => Some(Self::Bars),
            Some(Self::Bars) => Some(Self::Aura),
            Some(Self::Aura) => Some(Self::Ripples),
            Some(Self::Ripples) => Some(Self::WaveTear),
            Some(Self::WaveTear) => None,
        }
    }

    pub fn tooltip_label(&self) -> &'static str {
        match self {
            Self::Bars => "Visualizer: Chromatic Glass Bars (click to cycle, right-click off)",
            Self::Aura => "Visualizer: Vinyl Groove Aura (click to cycle, right-click off)",
            Self::Ripples => "Visualizer: Liquid Cover Ripples (click to cycle, right-click off)",
            Self::WaveTear => "Visualizer: Wave Tear (click to cycle, right-click off)",
        }
    }
}

/// Decodes and resizes album art once into a 256×256 RGBA8 buffer for real-time
/// liquid ripple pixel-displacement in the Mini Player.
pub fn decode_mini_vis_source(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = ::image::load_from_memory(bytes).ok()?;
    let resized = img.resize_exact(256, 256, ::image::imageops::FilterType::Triangle);
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

/// Real-time optical water-ripple pixel displacement + chromatic refraction shader
/// applied directly to the album artwork pixels. Runs in < 1 ms at 256×256 in release.
pub fn render_rippled_cover(
    w: u32,
    h: u32,
    src: &[u8],
    vis: &MiniVisRuntimeState,
) -> iced::widget::image::Handle {
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    let inv_diag = 1.0 / (cx * cx + cy * cy).sqrt().max(1.0);
    let t = vis.tick as f32 * 0.14;
    let bass = vis.bass_energy;
    let rms = vis.rms_energy;

    // Pre-extract active ripples into a small stack slice for inner-loop speed
    let mut active_ripples = [(0.0f32, 0.0f32); 6];
    let mut n_rip = 0usize;
    for rip in &vis.ripples {
        if n_rip < 6 {
            active_ripples[n_rip] = (rip.radius, rip.strength);
            n_rip += 1;
        }
    }

    let mut out = vec![0u8; (w * h * 4) as usize];
    let w_i = w as i32;
    let h_i = h as i32;
    let max_x = w_i - 1;
    let max_y = h_i - 1;

    let sample_channel = |sx: i32, sy: i32, ch: usize| -> u8 {
        let cx_i = sx.clamp(0, max_x) as usize;
        let cy_i = sy.clamp(0, max_y) as usize;
        src[(cy_i * w as usize + cx_i) * 4 + ch]
    };

    for y in 0..h {
        let dy = y as f32 - cy;
        let row_off = (y * w) as usize;
        for x in 0..w {
            let dx = x as f32 - cx;
            let dist_sq = dx * dx + dy * dy;
            let dist = dist_sq.sqrt();
            let r_norm = dist * inv_diag;

            let (ux, uy) = if dist > 0.5 {
                (dx / dist, dy / dist)
            } else {
                (0.0, 0.0)
            };

            // 1. Sum bass-triggered expanding concentric shockwaves
            let mut disp = 0.0f32;
            let mut slope = 0.0f32;
            for k in 0..n_rip {
                let (rip_r, strength) = active_ripples[k];
                let d = r_norm - rip_r;
                if d.abs() < 0.24 {
                    // Sharp Gaussian-windowed sinusoidal wave packet
                    let env = (-d * d * 55.0).exp() * strength;
                    let phase = d * 36.0;
                    disp += phase.sin() * env * 13.5;
                    slope += phase.cos() * env;
                }
            }

            // 2. Continuous subtle acoustic surface shimmer driven by bass & RMS energy
            if rms > 0.03 {
                let wave_phase = r_norm * 24.0 - t;
                let cont_amp = (bass * 3.8 + rms * 1.6) * (1.0 - r_norm * 0.35).max(0.2);
                disp += wave_phase.sin() * cont_amp;
                slope += wave_phase.cos() * (bass * 0.35 + rms * 0.15);
            }

            // 3. Optical refraction with subtle RGB chromatic dispersion
            let rx = (x as f32 - ux * disp * 1.18).round() as i32;
            let ry = (y as f32 - uy * disp * 1.18).round() as i32;
            let gx = (x as f32 - ux * disp).round() as i32;
            let gy = (y as f32 - uy * disp).round() as i32;
            let bx = (x as f32 - ux * disp * 0.82).round() as i32;
            let by = (y as f32 - uy * disp * 0.82).round() as i32;

            // Directional specular water-crest highlight & trough shading
            let light = slope * (ux * 0.65 + uy * 0.75) * 34.0;

            let r_val = (sample_channel(rx, ry, 0) as f32 + light).clamp(0.0, 255.0) as u8;
            let g_val = (sample_channel(gx, gy, 1) as f32 + light).clamp(0.0, 255.0) as u8;
            let b_val = (sample_channel(bx, by, 2) as f32 + light).clamp(0.0, 255.0) as u8;

            let idx = (row_off + x as usize) * 4;
            out[idx] = r_val;
            out[idx + 1] = g_val;
            out[idx + 2] = b_val;
            out[idx + 3] = 255;
        }
    }

    iced::widget::image::Handle::from_rgba(w, h, out)
}

/// Real-time horizontal left-to-right audio waveform pixel-tear & warp shader.
/// Pixels above and below the live soundwave curve are sheared apart with chromatic
/// split so the glowing waveform graphic appears to physically rip & warp the album art.
pub fn render_wave_tear_cover(
    w: u32,
    h: u32,
    src: &[u8],
    vis: &MiniVisRuntimeState,
) -> iced::widget::image::Handle {
    let wf = w as f32;
    let hf = h as f32;
    let t = vis.tick as f32 * 0.14;
    let bass = vis.bass_energy;
    let rms = vis.rms_energy;

    // Precompute the left-to-right waveform center Y and local energy for every column x
    let mut wave_y = vec![hf * 0.5; w as usize];
    let mut wave_e = vec![0.0f32; w as usize];
    for x in 0..w {
        let fx = x as f32 / wf.max(1.0);
        let bin_f = fx * 42.0;
        let b0 = (bin_f as usize).min(47);
        let b1 = (b0 + 1).min(47);
        let frac = bin_f - b0 as f32;
        let energy = vis.smoothed[b0] * (1.0 - frac) + vis.smoothed[b1] * frac;
        let env = (fx * std::f32::consts::PI).sin().powf(0.45);
        let carrier = (fx * 14.0 - t).sin() * (0.35 + energy * 0.65)
            + (fx * 27.0 + t * 1.4).sin() * (energy * 0.35);
        let amp = hf * (0.04 + energy * 0.22 + bass * 0.06) * env;
        wave_y[x as usize] = hf * 0.52 + carrier * amp;
        wave_e[x as usize] = (energy + bass * 0.35).clamp(0.0, 1.2);
    }

    let mut out = vec![0u8; (w * h * 4) as usize];
    let max_x = w as i32 - 1;
    let max_y = h as i32 - 1;

    let sample_channel = |sx: i32, sy: i32, ch: usize| -> u8 {
        let cx_i = sx.clamp(0, max_x) as usize;
        let cy_i = sy.clamp(0, max_y) as usize;
        src[(cy_i * w as usize + cx_i) * 4 + ch]
    };

    let band_half = hf * 0.20;
    for y in 0..h {
        let yf = y as f32;
        let row_off = (y * w) as usize;
        for x in 0..w {
            let xi = x as usize;
            let dy = yf - wave_y[xi];
            let abs_dy = dy.abs();
            let energy = wave_e[xi];

            let (disp_x, disp_y, chroma, gleam) = if abs_dy < band_half && (energy > 0.03 || rms > 0.03) {
                let norm = abs_dy / band_half;
                let falloff = (1.0 - norm) * (1.0 - norm);
                let sign = if dy >= 0.0 { 1.0 } else { -1.0 };
                let strength = (energy * 0.85 + rms * 0.30).clamp(0.0, 1.25);
                // Part the pixels vertically away from the wave and shear horizontally in opposite directions
                let dy_warp = sign * falloff * strength * 16.0;
                let dx_warp = sign * falloff * strength * 12.0 * ((x as f32 * 0.08 - t).cos());
                let ch = falloff * strength * 5.5;
                let gl = (-norm * norm * 18.0).exp() * strength * 36.0;
                (dx_warp, dy_warp, ch, gl)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };

            let rx = (x as f32 - disp_x - chroma).round() as i32;
            let ry = (yf - disp_y).round() as i32;
            let gx = (x as f32 - disp_x).round() as i32;
            let gy = (yf - disp_y).round() as i32;
            let bx = (x as f32 - disp_x + chroma).round() as i32;
            let by = (yf - disp_y).round() as i32;

            let idx = (row_off + xi) * 4;
            out[idx] = (sample_channel(rx, ry, 0) as f32 + gleam).clamp(0.0, 255.0) as u8;
            out[idx + 1] = (sample_channel(gx, gy, 1) as f32 + gleam).clamp(0.0, 255.0) as u8;
            out[idx + 2] = (sample_channel(bx, by, 2) as f32 + gleam).clamp(0.0, 255.0) as u8;
            out[idx + 3] = 255;
        }
    }

    iced::widget::image::Handle::from_rgba(w, h, out)
}

#[derive(Debug, Clone, Copy)]
pub struct BassRipple {
    pub radius: f32,   // 0.0 (center) .. 1.05 (past corners)
    pub strength: f32, // 0.3 .. 1.0
    pub use_secondary: bool,
}

#[derive(Debug, Clone)]
pub struct MiniVisRuntimeState {
    pub smoothed: [f32; 48],
    pub peaks: [f32; 48],
    pub peak_vel: [f32; 48],
    pub bass_energy: f32,
    pub prev_bass: f32,
    pub rms_energy: f32,
    pub ripples: Vec<BassRipple>,
    pub cooldown: u32,
    pub tick: u32,
}

impl Default for MiniVisRuntimeState {
    fn default() -> Self {
        Self {
            smoothed: [0.0; 48],
            peaks: [0.0; 48],
            peak_vel: [0.0; 48],
            bass_energy: 0.0,
            prev_bass: 0.0,
            rms_energy: 0.0,
            ripples: Vec::new(),
            cooldown: 0,
            tick: 0,
        }
    }
}

impl MiniVisRuntimeState {
    pub fn step(&mut self, raw_bands: &[f32; crate::audio::spectrum::NUM_BANDS], sensitivity: f32, playing: bool) {
        self.tick = self.tick.wrapping_add(1);
        let sens = sensitivity.clamp(0.3, 2.5);

        // Downsample 144 FFT bands -> 48 crisp visual bins
        let mut bass_acc = 0.0f32;
        let mut rms_acc = 0.0f32;
        for i in 0..48 {
            let b0 = i * 3;
            let raw = if playing {
                ((raw_bands[b0] + raw_bands[b0 + 1] + raw_bands[b0 + 2]) / 3.0 * sens).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // Fast attack, graceful release
            if raw > self.smoothed[i] {
                self.smoothed[i] = self.smoothed[i] * 0.35 + raw * 0.65;
            } else {
                self.smoothed[i] = (self.smoothed[i] * 0.84).max(0.0);
            }

            if self.smoothed[i] >= self.peaks[i] {
                self.peaks[i] = self.smoothed[i];
                self.peak_vel[i] = 0.0;
            } else {
                self.peak_vel[i] += 0.0045;
                self.peaks[i] = (self.peaks[i] - self.peak_vel[i]).max(self.smoothed[i]);
            }

            if i < 8 {
                bass_acc += self.smoothed[i];
            }
            rms_acc += self.smoothed[i] * self.smoothed[i];
        }

        let new_bass = (bass_acc / 8.0).clamp(0.0, 1.0);
        let delta_bass = new_bass - self.prev_bass;
        self.prev_bass = self.bass_energy;
        self.bass_energy = self.bass_energy * 0.55 + new_bass * 0.45;
        self.rms_energy = self.rms_energy * 0.7 + (rms_acc / 48.0).sqrt().clamp(0.0, 1.0) * 0.3;

        if self.cooldown > 0 {
            self.cooldown -= 1;
        }
        // Trigger a new acoustic shockwave ring on punchy bass transients
        if playing && self.cooldown == 0 && (delta_bass > 0.095 || (new_bass > 0.56 && self.tick % 14 == 0)) {
            self.ripples.push(BassRipple {
                radius: 0.05,
                strength: (0.45 + new_bass * 0.55).clamp(0.4, 1.0),
                use_secondary: (self.tick / 7) % 2 == 1,
            });
            if self.ripples.len() > 6 {
                self.ripples.remove(0);
            }
            self.cooldown = 7;
        }

        for r in &mut self.ripples {
            r.radius += 0.022 + r.strength * 0.012;
            r.strength *= 0.968;
        }
        self.ripples.retain(|r| r.radius < 1.15 && r.strength > 0.04);
    }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

// ── Mini Player Visualizer Canvas ──────────────────────────────────────────────

struct MiniVisualizerCanvas {
    mode: MiniVisualizerMode,
    palette: CoverPalette,
    vis: MiniVisRuntimeState,
}

impl canvas::Program<Message> for MiniVisualizerCanvas {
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
        let pal = self.palette;

        match self.mode {
            // ── Mode 1: Chromatic Glass Bars ────────────────────────────────────
            MiniVisualizerMode::Bars => {
                // Feather-soft lower scrim so bars remain legible on busy/bright covers
                let scrim_h = h * 0.44;
                let steps = 10;
                for s in 0..steps {
                    let frac = (s as f32 + 1.0) / steps as f32;
                    let strip_h = scrim_h / steps as f32 + 0.5;
                    let y = h - scrim_h + (s as f32 / steps as f32) * scrim_h;
                    let base_alpha = if pal.is_overall_light { 0.30 } else { 0.46 };
                    let scrim_col = if pal.is_overall_light {
                        Color::from_rgba(0.96, 0.96, 0.98, frac * frac * base_alpha)
                    } else {
                        Color::from_rgba(0.03, 0.04, 0.07, frac * frac * base_alpha)
                    };
                    frame.fill_rectangle(Point::new(0.0, y), Size::new(w, strip_h), scrim_col);
                }

                let bar_count = 36usize;
                let pad_x = 12.0f32;
                let usable_w = (w - pad_x * 2.0).max(40.0);
                let slot_w = usable_w / bar_count as f32;
                let bar_w = (slot_w * 0.66).max(2.5);
                let baseline_y = h - 14.0;
                let max_bar_h = (h * 0.36).max(36.0);

                for i in 0..bar_count {
                    let bin = (i * 44) / bar_count;
                    let val = self.vis.smoothed[bin].clamp(0.0, 1.0);
                    let peak = self.vis.peaks[bin].clamp(0.0, 1.0);
                    let t = i as f32 / (bar_count - 1).max(1) as f32;

                    let bar_col = if t < 0.5 {
                        lerp_color(pal.primary, pal.secondary, t * 2.0)
                    } else {
                        lerp_color(pal.secondary, pal.highlight, (t - 0.5) * 2.0)
                    };

                    let bh = (val * max_bar_h).max(2.5);
                    let bx = pad_x + i as f32 * slot_w + (slot_w - bar_w) * 0.5;
                    let by = baseline_y - bh;

                    // Soft vertical halo behind active bar
                    if val > 0.12 {
                        frame.fill_rectangle(
                            Point::new(bx - 1.5, by - 2.0),
                            Size::new(bar_w + 3.0, bh + 2.0),
                            theme::with_alpha(bar_col, 0.22 * val),
                        );
                    }

                    // Translucent glass bar body
                    frame.fill_rectangle(
                        Point::new(bx, by),
                        Size::new(bar_w, bh),
                        theme::with_alpha(bar_col, 0.80),
                    );

                    // Subtle mirror reflection beneath baseline
                    let refl_h = (bh * 0.20).min(11.0);
                    frame.fill_rectangle(
                        Point::new(bx, baseline_y + 2.0),
                        Size::new(bar_w, refl_h),
                        theme::with_alpha(bar_col, 0.24),
                    );

                    // Gravity peak cap
                    let py = (baseline_y - (peak * max_bar_h).max(3.0) - 2.5).max(8.0);
                    frame.fill_rectangle(
                        Point::new(bx, py),
                        Size::new(bar_w, 2.5),
                        theme::with_alpha(pal.highlight, 0.92),
                    );
                }
            }

            // ── Mode 2: Vinyl Groove Aura (Perimeter Frame + Radial Halo) ───────
            MiniVisualizerMode::Aura => {
                let cx = w * 0.5;
                let cy = h * 0.5;
                let min_dim = w.min(h);
                let bass = self.vis.bass_energy;
                let t_anim = self.vis.tick as f32 * 0.03;

                // 1. Beat-reactive edge bloom / corner light leaks hugging all 4 sides
                let edge_thick = (min_dim * (0.045 + bass * 0.085)).clamp(8.0, 42.0);
                let edge_layers = 5;
                for l in 0..edge_layers {
                    let frac = 1.0 - (l as f32 / edge_layers as f32);
                    let inset = (l as f32 / edge_layers as f32) * edge_thick;
                    let alpha = frac * frac * (0.14 + bass * 0.28);
                    let col = lerp_color(pal.primary, pal.secondary, (t_anim.sin() * 0.5 + 0.5) * 0.6);
                    let border_col = theme::with_alpha(col, alpha);
                    let thick = (edge_thick / edge_layers as f32) + 1.0;
                    // Top, Bottom, Left, Right frame bands
                    frame.fill_rectangle(Point::new(inset, inset), Size::new((w - inset * 2.0).max(1.0), thick), border_col);
                    frame.fill_rectangle(Point::new(inset, h - inset - thick), Size::new((w - inset * 2.0).max(1.0), thick), border_col);
                    frame.fill_rectangle(Point::new(inset, inset), Size::new(thick, (h - inset * 2.0).max(1.0)), border_col);
                    frame.fill_rectangle(Point::new(w - inset - thick, inset), Size::new(thick, (h - inset * 2.0).max(1.0)), border_col);
                }

                // 2. Concentric subtle vinyl-groove rings near outer perimeter (leaves center clear!)
                let base_r = min_dim * 0.36 + bass * min_dim * 0.025;
                for g in 0..3 {
                    let gr = base_r + g as f32 * (min_dim * 0.035);
                    let groove_col = theme::with_alpha(pal.highlight, 0.14 + bass * 0.12 - g as f32 * 0.03);
                    frame.stroke(
                        &CanvasPath::circle(Point::new(cx, cy), gr),
                        Stroke::default().with_color(groove_col).with_width(1.1),
                    );
                }

                // 3. 64-spoke radial frequency aura pulsing outward from the outer ring
                let spokes = 64usize;
                let max_spoke = min_dim * 0.135;
                for i in 0..spokes {
                    let bin = ((i * 2) % 44).min(47);
                    let val = self.vis.smoothed[bin];
                    let angle = (i as f32 / spokes as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2 + t_anim * 0.12;
                    let r_in = base_r - val * (min_dim * 0.022);
                    let r_out = base_r + 3.0 + val * max_spoke;

                    let p0 = Point::new(cx + angle.cos() * r_in, cy + angle.sin() * r_in);
                    let p1 = Point::new(cx + angle.cos() * r_out, cy + angle.sin() * r_out);
                    let mix_t = (angle.sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                    let col = lerp_color(pal.primary, pal.secondary, mix_t);

                    frame.stroke(
                        &CanvasPath::line(p0, p1),
                        Stroke::default()
                            .with_color(theme::with_alpha(col, 0.35 + val * 0.58))
                            .with_width(2.4)
                            .with_line_cap(LineCap::Round),
                    );

                    // Sparkling tip mote on high peaks
                    if val > 0.42 {
                        let spark_r = r_out + 4.5 + val * 6.0;
                        let sp = Point::new(cx + angle.cos() * spark_r, cy + angle.sin() * spark_r);
                        frame.fill(
                            &CanvasPath::circle(sp, 1.8 + val * 1.4),
                            theme::with_alpha(pal.highlight, 0.85),
                        );
                    }
                }
            }

            // ── Mode 3: Ripples (rendered directly in art_layer pixels) ─────────
            MiniVisualizerMode::Ripples => {}

            // ── Mode 4: Wave Tear (glowing L→R waveform ribbon tearing the cover) ─
            MiniVisualizerMode::WaveTear => {
                let samples = 64usize;
                let t = self.vis.tick as f32 * 0.14;
                let bass = self.vis.bass_energy;

                // Build exact matching left-to-right waveform path right over the pixel tear seam
                let wave_path = CanvasPath::new(|b| {
                    for i in 0..=samples {
                        let fx = i as f32 / samples as f32;
                        let x = fx * w;
                        let bin_f = fx * 42.0;
                        let b0 = (bin_f as usize).min(47);
                        let b1 = (b0 + 1).min(47);
                        let frac = bin_f - b0 as f32;
                        let energy = self.vis.smoothed[b0] * (1.0 - frac) + self.vis.smoothed[b1] * frac;
                        let env = (fx * std::f32::consts::PI).sin().powf(0.45);
                        let carrier = (fx * 14.0 - t).sin() * (0.35 + energy * 0.65)
                            + (fx * 27.0 + t * 1.4).sin() * (energy * 0.35);
                        let amp = h * (0.04 + energy * 0.22 + bass * 0.06) * env;
                        let pt = Point::new(x, h * 0.52 + carrier * amp);
                        if i == 0 {
                            b.move_to(pt);
                        } else {
                            b.line_to(pt);
                        }
                    }
                });

                // Outer cover-colored chromatic aura + mid secondary glow + crisp bright core
                frame.stroke(
                    &wave_path,
                    Stroke::default()
                        .with_color(theme::with_alpha(pal.secondary, 0.38))
                        .with_width(12.0)
                        .with_line_cap(LineCap::Round),
                );
                frame.stroke(
                    &wave_path,
                    Stroke::default()
                        .with_color(theme::with_alpha(pal.primary, 0.72))
                        .with_width(5.5)
                        .with_line_cap(LineCap::Round),
                );
                frame.stroke(
                    &wave_path,
                    Stroke::default()
                        .with_color(theme::with_alpha(pal.highlight, 0.94))
                        .with_width(2.2)
                        .with_line_cap(LineCap::Round),
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

// ── Top-Left Folded Page-Corner Peel Canvas ────────────────────────────────────

struct CoverCornerPeelCanvas {
    /// 0.0 = completely flat; 1.0 = full tactile folded page corner.
    peel: f32,
    is_back: bool,
    palette: CoverPalette,
}

impl canvas::Program<Message> for CoverCornerPeelCanvas {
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
        let p = self.peel.clamp(0.0, 1.0);
        if p < 0.015 {
            return vec![frame.into_geometry()];
        }

        let max_size = bounds.width.min(bounds.height).min(78.0);
        let s = (16.0 + p * (max_size - 16.0)).clamp(16.0, max_size);

        // 1. Revealed triangle underneath the peeled corner (top-left triangle: (0,0)-(s,0)-(0,s))
        let underneath = CanvasPath::new(|b| {
            b.move_to(Point::new(0.0, 0.0));
            b.line_to(Point::new(s, 0.0));
            b.line_to(Point::new(0.0, s));
            b.close();
        });

        let reveal_bg = if self.is_back {
            // Peeking back at the album cover accent
            lerp_color(self.palette.primary, theme::surface0(), 0.35)
        } else {
            // Peeking at the vinyl liner-notes back cover
            Color::from_rgb(0.14, 0.16, 0.22)
        };
        frame.fill(&underneath, reveal_bg);

        // Subtle miniature liner-notes rule lines peeking on the front-to-back peel
        if !self.is_back && s > 28.0 {
            let accent_line = theme::with_alpha(self.palette.highlight, 0.45 * p);
            for row_i in 0..3 {
                let ly = 11.0 + row_i as f32 * 8.0;
                let max_x = (s - ly - 9.0).max(0.0);
                if max_x > 8.0 {
                    frame.stroke(
                        &CanvasPath::line(Point::new(8.0, ly), Point::new(8.0 + max_x * 0.72, ly)),
                        Stroke::default()
                            .with_color(if row_i == 0 { accent_line } else { Color::from_rgba(0.85, 0.88, 0.94, 0.28 * p) })
                            .with_width(if row_i == 0 { 2.2 } else { 1.4 })
                            .with_line_cap(LineCap::Round),
                    );
                }
            }
        }

        // 2. Soft diagonal drop shadow cast onto the cover beneath the folded flap
        let shadow_off = 5.0 * p;
        let shadow = CanvasPath::new(|b| {
            b.move_to(Point::new(s, 0.0));
            b.quadratic_curve_to(
                Point::new(s + shadow_off, s * 0.62),
                Point::new(s * 0.88 + shadow_off, s * 0.88 + shadow_off),
            );
            b.quadratic_curve_to(
                Point::new(s * 0.62, s + shadow_off),
                Point::new(0.0, s),
            );
            b.close();
        });
        frame.fill(&shadow, Color::from_rgba(0.0, 0.0, 0.0, 0.36 * p));

        // 3. Folded-over curled paper flap triangle ((s,0) -> curled tip near (s,s) -> (0,s))
        let tip = Point::new(s * 0.92, s * 0.92);
        let flap = CanvasPath::new(|b| {
            b.move_to(Point::new(s, 0.0));
            b.quadratic_curve_to(Point::new(s * 0.96, s * 0.56), tip);
            b.quadratic_curve_to(Point::new(s * 0.56, s * 0.96), Point::new(0.0, s));
            b.close();
        });

        let (flap_fill, crease_col) = if self.is_back {
            (
                Color::from_rgb(0.24, 0.27, 0.36),
                theme::with_alpha(self.palette.highlight, 0.65),
            )
        } else if self.palette.top_left_light {
            (
                Color::from_rgb(0.82, 0.84, 0.88),
                Color::from_rgba(0.18, 0.20, 0.26, 0.45),
            )
        } else {
            (
                Color::from_rgb(0.88, 0.90, 0.94),
                Color::from_rgba(1.0, 1.0, 1.0, 0.55),
            )
        };
        frame.fill(&flap, flap_fill);

        // Specular paper curl highlight stripe along the inner fold crease
        let highlight_band = CanvasPath::new(|b| {
            b.move_to(Point::new(s, 0.0));
            b.line_to(Point::new(s * 0.72, s * 0.72));
            b.line_to(Point::new(0.0, s));
            b.close();
        });
        frame.fill(
            &highlight_band,
            Color::from_rgba(1.0, 1.0, 1.0, if self.is_back { 0.10 } else { 0.28 }),
        );

        // Crisp paper fold edge outline
        frame.stroke(
            &flap,
            Stroke::default().with_color(crease_col).with_width(1.1),
        );

        vec![frame.into_geometry()]
    }
}

// ── Full Album Art Lightbox (Front Art + 3D Flip + Back Liner-Notes Sleeve) ────

fn fmt_duration_mmss(d: Duration) -> String {
    let total = d.as_secs();
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn meta_cell<'a>(
    label: &'static str,
    value: Element<'a, Message>,
) -> Element<'a, Message> {
    container(
        column![
            text(label)
                .size(10)
                .font(icons::ui_font_bold())
                .color(theme::overlay0()),
            Space::with_height(4),
            value,
        ]
        .width(Length::Fill),
    )
    .width(Length::FillPortion(1))
    .padding([10, 14])
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(theme::surface0(), 0.42))),
        border: iced::Border {
            color: theme::with_alpha(theme::overlay0(), 0.22),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    })
    .into()
}

/// Computes the exact fitted `(art_w, art_h)` of the album sleeve inside the window.
pub fn lightbox_art_dimensions(window_w: f32, window_h: f32, aspect: f32) -> (f32, f32) {
    let avail_w = (window_w - 88.0).max(200.0);
    let avail_h = (window_h - 88.0).max(200.0);
    let aspect = if aspect.is_finite() && aspect > 0.05 { aspect } else { 1.0 };
    if avail_w / avail_h > aspect {
        (avail_h * aspect, avail_h)
    } else {
        (avail_w, avail_w / aspect)
    }
}

pub fn album_lightbox_view<'a>(
    state: &'a AppState,
    handle: &'a iced::widget::image::Handle,
    aspect: f32,
) -> Element<'a, Message> {
    let palette = state.cover_palette();
    let (art_w, art_h) = lightbox_art_dimensions(state.window_width, state.window_height, aspect);

    // 3D horizontal perspective flip factor: 0.0 = Front, 0.5 = 90° edge, 1.0 = Back sleeve
    let flip = state.cover_viewer_flip_progress.clamp(0.0, 1.0);
    let show_back = flip >= 0.5;
    let cos_angle = (flip * std::f32::consts::PI).cos();
    let width_scale = cos_angle.abs().max(0.05);
    let current_w = (art_w * width_scale).max(20.0);
    let is_mid_flip = width_scale < 0.94;

    let display_track = state.display_track();

    // Shared top-left folded page corner (peels smoothly as cursor approaches)
    let corner_size = 86.0f32.min(art_w * 0.28).min(art_h * 0.28);
    let peel_canvas = Canvas::new(CoverCornerPeelCanvas {
        peel: state.cover_viewer_peel,
        is_back: show_back,
        palette,
    })
    .width(Length::Fixed(corner_size))
    .height(Length::Fixed(corner_size));

    let corner_tip_label = if show_back {
        "Flip back to Album Art"
    } else {
        "Flip for Album Info"
    };

    let corner_hotzone: Element<'a, Message> = if is_mid_flip {
        Space::new(Length::Fixed(0.0), Length::Fixed(0.0)).into()
    } else {
        let trigger = mouse_area(peel_canvas)
            .on_press(Message::FlipCoverViewer)
            .interaction(iced::mouse::Interaction::Pointer);

        let with_tip: Element<'a, Message> = if state.cover_viewer_peel > 0.25 {
            tooltip(
                trigger,
                container(
                    text(corner_tip_label)
                        .size(11)
                        .font(icons::ui_font())
                        .color(theme::text()),
                )
                .padding([4, 8])
                .style(|_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::surface0())),
                    border: iced::Border {
                        color: theme::overlay0(),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }),
                tooltip::Position::Right,
            )
            .into()
        } else {
            trigger.into()
        };

        container(with_tip)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Top)
            .into()
    };

    // Shared top-right adaptive-contrast omaTUNES Mini Player button
    let mini_btn_dark_fg = if show_back { false } else { palette.top_right_light };
    let top_right_mini: Element<'a, Message> = if is_mid_flip {
        Space::new(Length::Fixed(0.0), Length::Fixed(0.0)).into()
    } else {
        let mini_btn = tooltip(
            button(
                image(icons::mini_player_icon_handle(mini_btn_dark_fg))
                    .width(34)
                    .height(34)
                    .content_fit(iced::ContentFit::Contain),
            )
            .on_press(Message::OpenMiniPlayer)
            .padding(4)
            .style(iced::widget::button::text),
            container(
                text("Open Mini Player")
                    .size(11)
                    .font(icons::ui_font())
                    .color(theme::text()),
            )
            .padding([4, 8])
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                border: iced::Border {
                    color: theme::overlay0(),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }),
            tooltip::Position::Left,
        );

        container(mini_btn)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Top)
            .padding(14)
            .into()
    };

    // Build either the Front Cover or Back Liner-Notes Sleeve
    let card_face: Element<'a, Message> = if !show_back {
        let cover = image(handle.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced::ContentFit::Fill);

        let cover_dismiss = mouse_area(cover)
            .on_press(Message::CloseCoverViewer)
            .on_right_press(Message::CloseCoverViewer)
            .interaction(iced::mouse::Interaction::Pointer);

        let mut layers = stack![cover_dismiss, corner_hotzone, top_right_mini];

        // Physical turn-shading veil while rotating through 90°
        if is_mid_flip {
            let shade_alpha = (1.0 - width_scale) * 0.55;
            layers = layers.push(
                container(Space::new(Length::Fill, Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, shade_alpha))),
                        ..Default::default()
                    }),
            );
        }

        container(layers)
            .width(Length::Fixed(current_w))
            .height(Length::Fixed(art_h))
            .into()
    } else {
        // ── Back of Album Sleeve: Human-Readable Offline Album Metadata ────────
        let album_name = display_track
            .map(|t| if t.album.trim().is_empty() { "Unknown Album".to_string() } else { t.album.clone() })
            .unwrap_or_else(|| "Unknown Album".to_string());

        let track_artist = display_track
            .map(|t| if t.artist.trim().is_empty() { "Unknown Artist".to_string() } else { t.artist.clone() })
            .unwrap_or_else(|| "Unknown Artist".to_string());

        // Gather every track on this album from the library (sorted by disc, track #, title)
        let mut album_tracks: Vec<&Track> = if let Some(dt) = display_track {
            let mut list: Vec<&Track> = state
                .all_tracks
                .iter()
                .filter(|t| t.album == dt.album)
                .collect();
            if list.is_empty() {
                list.push(dt);
            }
            list
        } else {
            Vec::new()
        };
        album_tracks.sort_by(|a, b| {
            a.disc_number
                .unwrap_or(1)
                .cmp(&b.disc_number.unwrap_or(1))
                .then_with(|| a.track_number.unwrap_or(u32::MAX).cmp(&b.track_number.unwrap_or(u32::MAX)))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });

        // Derive clean album-level artist display (prefer Album Artist if set on the album)
        let album_artist_opt = display_track
            .and_then(|t| t.album_artist.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                album_tracks
                    .iter()
                    .find_map(|t| t.album_artist.as_deref().map(str::trim).filter(|s| !s.is_empty()))
            });

        let primary_artist = album_artist_opt
            .map(|s| s.to_string())
            .unwrap_or_else(|| track_artist.clone());

        // Collect unique years, genres, total duration, likes, plays, discs
        let year = display_track
            .and_then(|t| t.year)
            .or_else(|| album_tracks.iter().find_map(|t| t.year));

        let mut genres: Vec<String> = Vec::new();
        for t in &album_tracks {
            for g in t.genres() {
                let g = g.trim();
                if !g.is_empty() && g != "Unknown" && !genres.iter().any(|x| x.eq_ignore_ascii_case(g)) {
                    genres.push(g.to_string());
                }
            }
        }
        let genre_str = if genres.is_empty() {
            None
        } else {
            Some(genres.iter().take(3).cloned().collect::<Vec<_>>().join(" · "))
        };

        let total_dur: Duration = album_tracks.iter().map(|t| t.duration).sum();
        let track_count = album_tracks.len();
        let total_plays: u32 = album_tracks.iter().map(|t| t.play_count).sum();
        let liked_count: usize = album_tracks.iter().filter(|t| t.liked).count();
        let multi_disc = album_tracks
            .iter()
            .filter_map(|t| t.disc_number)
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 1;

        let sleeve_accent = if palette.is_overall_light {
            theme::accent()
        } else {
            palette.highlight
        };

        // Structured editorial metadata grid (large, clear, labeled — not tiny pills)
        let year_str = year
            .map(|y| y.to_string())
            .unwrap_or_else(|| "—".to_string());
        let genre_display = genre_str
            .clone()
            .unwrap_or_else(|| "—".to_string());
        let runtime_display = format!(
            "{track_count} {} · {}",
            if track_count == 1 { "track" } else { "tracks" },
            fmt_duration_mmss(total_dur)
        );
        let format_display = state
            .cover_viewer_tech_info
            .as_ref()
            .map(|t| t.summary())
            .unwrap_or_else(|| "Offline Library".to_string());

        let meta_row_1 = row![
            meta_cell(
                "YEAR",
                text(year_str)
                    .size(18)
                    .font(icons::ui_font_bold())
                    .color(sleeve_accent)
                    .into(),
            ),
            meta_cell(
                "GENRE",
                text(genre_display.clone())
                    .size(16)
                    .font(icons::ui_font_for_bold(&genre_display))
                    .shaping(icons::shaping_for(&genre_display))
                    .color(theme::text())
                    .into(),
            ),
            meta_cell(
                "RUNTIME",
                text(runtime_display)
                    .size(16)
                    .font(icons::ui_font_bold())
                    .color(theme::text())
                    .into(),
            ),
        ]
        .spacing(10)
        .width(Length::Fill);

        let liked_val: Element<'a, Message> = row![
            text(icons::ICON_HEART)
                .font(icons::NERD_FONT_MONO)
                .size(15)
                .color(if liked_count > 0 { theme::red() } else { theme::overlay0() }),
            Space::with_width(6),
            text(format!("{liked_count} / {track_count} liked"))
                .size(16)
                .font(icons::ui_font_bold())
                .color(theme::text()),
        ]
        .align_y(Alignment::Center)
        .into();

        let plays_val: Element<'a, Message> = text(format!(
            "{total_plays} {}",
            if total_plays == 1 { "play" } else { "plays" }
        ))
        .size(16)
        .font(icons::ui_font_bold())
        .color(theme::text())
        .into();

        let meta_row_2 = row![
            meta_cell(
                "AUDIO FORMAT",
                text(format_display)
                    .size(15)
                    .font(icons::ui_font_bold())
                    .color(theme::text())
                    .into(),
            ),
            meta_cell("LOVED", liked_val),
            meta_cell("TOTAL PLAYS", plays_val),
        ]
        .spacing(10)
        .width(Length::Fill);

        // Scrollable album tracklist (generous, bold, fills the full back cover)
        let current_playing_id = state.current_track.as_ref().map(|t| t.id);
        let mut list_col = column![].spacing(4).width(Length::Fill);
        let mut last_disc: Option<u32> = None;

        for (idx, tr) in album_tracks.iter().enumerate() {
            if multi_disc {
                let d_num = tr.disc_number.unwrap_or(1);
                if last_disc != Some(d_num) {
                    last_disc = Some(d_num);
                    if idx > 0 {
                        list_col = list_col.push(Space::with_height(10));
                    }
                    list_col = list_col.push(
                        container(
                            text(format!("DISC {d_num}"))
                                .size(12)
                                .font(icons::ui_font_bold())
                                .color(sleeve_accent),
                        )
                        .padding([4, 10]),
                    );
                }
            }

            let is_playing_row = current_playing_id == Some(tr.id);
            let num_el: Element<'a, Message> = if is_playing_row {
                text(if matches!(state.playback_state, PlaybackState::Playing) {
                    icons::ICON_PLAY
                } else {
                    icons::ICON_PAUSE
                })
                .font(icons::NERD_FONT_MONO)
                .size(14)
                .color(sleeve_accent)
                .width(Length::Fixed(34.0))
                .into()
            } else {
                let n = tr.track_number.unwrap_or((idx + 1) as u32);
                text(format!("{n:02}"))
                    .size(15)
                    .color(theme::overlay0())
                    .width(Length::Fixed(34.0))
                    .into()
            };

            let show_guest_artist = !tr.artist.trim().is_empty()
                && !tr.artist.eq_ignore_ascii_case(&primary_artist);

            let title_col: Element<'a, Message> = if show_guest_artist {
                column![
                    text(tr.title.clone())
                        .size(16)
                        .font(if is_playing_row {
                            icons::ui_font_for_bold(&tr.title)
                        } else {
                            icons::ui_font_for(&tr.title)
                        })
                        .shaping(icons::shaping_for(&tr.title))
                        .color(if is_playing_row { sleeve_accent } else { theme::text() }),
                    text(tr.artist.clone())
                        .size(13)
                        .font(icons::ui_font_for(&tr.artist))
                        .shaping(icons::shaping_for(&tr.artist))
                        .color(theme::subtext()),
                ]
                .spacing(2)
                .width(Length::Fill)
                .into()
            } else {
                text(tr.title.clone())
                    .size(16)
                    .font(if is_playing_row {
                        icons::ui_font_for_bold(&tr.title)
                    } else {
                        icons::ui_font_for(&tr.title)
                    })
                    .shaping(icons::shaping_for(&tr.title))
                    .color(if is_playing_row { sleeve_accent } else { theme::text() })
                    .width(Length::Fill)
                    .into()
            };

            let heart_el: Element<'a, Message> = if tr.liked {
                text(icons::ICON_HEART)
                    .font(icons::NERD_FONT_MONO)
                    .size(14)
                    .color(theme::red())
                    .into()
            } else {
                Space::with_width(0).into()
            };

            let plays_el: Element<'a, Message> = if tr.play_count > 0 {
                text(format!(
                    "{} {}",
                    tr.play_count,
                    if tr.play_count == 1 { "play" } else { "plays" }
                ))
                .size(13)
                .color(theme::overlay0())
                .into()
            } else {
                Space::with_width(0).into()
            };

            let dur_el = text(tr.duration_str())
                .size(15)
                .color(if is_playing_row { sleeve_accent } else { theme::subtext() });

            let track_row = row![
                num_el,
                title_col,
                heart_el,
                Space::with_width(if tr.liked { 10.0 } else { 0.0 }),
                plays_el,
                Space::with_width(if tr.play_count > 0 { 14.0 } else { 0.0 }),
                dur_el,
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill);

            let track_clone = (*tr).clone();
            let row_btn = button(track_row)
                .on_press(Message::PlayTrack(track_clone))
                .padding([9, 14])
                .width(Length::Fill)
                .style(move |_, status| {
                    let hovered = matches!(
                        status,
                        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
                    );
                    iced::widget::button::Style {
                        background: if is_playing_row {
                            Some(iced::Background::Color(theme::with_alpha(sleeve_accent, 0.16)))
                        } else if hovered {
                            Some(iced::Background::Color(theme::with_alpha(theme::surface0(), 0.72)))
                        } else {
                            None
                        },
                        text_color: theme::text(),
                        border: iced::Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                });

            list_col = list_col.push(row_btn);
        }

        let folder_label = display_track
            .and_then(|t| t.path.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.to_string());

        // Editorial hero row: framed miniature cover art visual on the left + huge bold Album & Artist on the right
        let mini_thumb = container(
            image(handle.clone())
                .width(96)
                .height(96)
                .content_fit(iced::ContentFit::Cover),
        )
        .width(Length::Fixed(96.0))
        .height(Length::Fixed(96.0))
        .style(move |_| iced::widget::container::Style {
            border: iced::Border {
                color: theme::with_alpha(sleeve_accent, 0.55),
                width: 1.5,
                radius: 6.0.into(),
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: [0.0, 4.0].into(),
                blur_radius: 12.0,
            },
            ..Default::default()
        });

        let mut title_stack = column![
            text(album_name.clone())
                .size(30)
                .font(icons::ui_font_for_bold(&album_name))
                .shaping(icons::shaping_for(&album_name))
                .color(theme::text()),
            Space::with_height(4),
            text(primary_artist.clone())
                .size(20)
                .font(icons::ui_font_for(&primary_artist))
                .shaping(icons::shaping_for(&primary_artist))
                .color(sleeve_accent),
        ]
        .width(Length::Fill);

        if album_artist_opt.is_some() && !track_artist.eq_ignore_ascii_case(&primary_artist) {
            title_stack = title_stack.push(Space::with_height(4)).push(
                text(format!("Now playing: {track_artist}"))
                    .size(13)
                    .font(icons::ui_font_for(&track_artist))
                    .shaping(icons::shaping_for(&track_artist))
                    .color(theme::subtext()),
            );
        }

        let hero_row = row![mini_thumb, Space::with_width(18), title_stack]
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let header_block = column![
            hero_row,
            Space::with_height(16),
            meta_row_1,
            Space::with_height(8),
            meta_row_2,
        ]
        .width(Length::Fill);

        let divider = container(Space::new(Length::Fill, Length::Fixed(1.0)))
            .style(move |_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::with_alpha(theme::surface0(), 0.9))),
                ..Default::default()
            });

        let footer_text = match folder_label {
            Some(dir) => format!("{dir}  ·  Click top-left corner to flip back  ·  Esc to close"),
            None => "Click top-left corner to flip back  ·  Esc to close".to_string(),
        };

        let sleeve_inner = column![
            container(header_block).padding(iced::Padding {
                top: 26.0,
                right: 48.0,
                bottom: 14.0,
                left: 48.0,
            }),
            divider,
            scrollable(container(list_col).padding([10, 16]))
                .height(Length::Fill)
                .width(Length::Fill),
            container(
                text(footer_text)
                    .size(10)
                    .color(theme::overlay0())
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Length::Fill)
            .center_x(Length::Fill)
            .padding([10, 16]),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        // Swallow clicks inside the back sleeve so scrolling/clicking never closes the lightbox
        let sleeve_card = mouse_area(
            container(sleeve_inner)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::mantle())),
                    border: iced::Border {
                        color: theme::with_alpha(sleeve_accent, 0.45),
                        width: 1.5,
                        radius: 8.0.into(),
                    },
                    shadow: iced::Shadow {
                        color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
                        offset: [0.0, 10.0].into(),
                        blur_radius: 28.0,
                    },
                    ..Default::default()
                }),
        )
        .on_press(Message::Noop);

        let mut layers = stack![sleeve_card, corner_hotzone, top_right_mini];
        if is_mid_flip {
            let shade_alpha = (1.0 - width_scale) * 0.55;
            layers = layers.push(
                container(Space::new(Length::Fill, Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, shade_alpha))),
                        ..Default::default()
                    }),
            );
        }

        container(layers)
            .width(Length::Fixed(current_w))
            .height(Length::Fixed(art_h))
            .into()
    };

    let dim_bg = mouse_area(
        container(Space::new(Length::Fill, Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.80))),
                ..Default::default()
            }),
    )
    .on_press(Message::CloseCoverViewer)
    .on_right_press(Message::CloseCoverViewer)
    .interaction(iced::mouse::Interaction::Pointer);

    let centered_sleeve = container(card_face)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    iced::widget::opaque(stack![dim_bg, centered_sleeve]).into()
}

// ── Standalone Mini Player View (with Top-Left Visualizer Toggle & Overlay) ────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiniPlayerTypography {
    pub title: f32,
    pub artist: f32,
    pub time: f32,
}

fn mini_player_tier(width: f32, height: f32) -> usize {
    let min_dim = width.min(height);
    if min_dim >= 460.0 {
        4
    } else if min_dim >= 360.0 {
        3
    } else if min_dim >= 300.0 {
        2
    } else if min_dim >= 250.0 {
        1
    } else {
        0
    }
}

/// Five responsive type tiers driven by the smaller window dimension. The
/// historical 24/19 px pairing is the second-largest tier at the default
/// 360px window; larger windows unlock one tier above and smaller windows
/// step down proportionally.
pub fn mini_player_typography(width: f32, height: f32) -> MiniPlayerTypography {
    match mini_player_tier(width, height) {
        4 => MiniPlayerTypography { title: 28.0, artist: 22.0, time: 12.0 },
        3 => MiniPlayerTypography { title: 24.0, artist: 19.0, time: 11.0 },
        2 => MiniPlayerTypography { title: 21.0, artist: 16.0, time: 10.0 },
        1 => MiniPlayerTypography { title: 18.0, artist: 14.0, time: 10.0 },
        _ => MiniPlayerTypography { title: 15.0, artist: 12.0, time: 9.0 },
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiniPlayerControlMetrics {
    pub nav_icon: u16,
    pub toggle_icon: u16,
    pub volume_icon: u16,
    pub heart_icon: u16,
    pub top_icon: u16,
    pub bar_pad_y: f32,
}

/// Responsive icon sizes and bar padding for the Mini Player overlay. The
/// current 36/32 px controls and 10 px bar padding stay at the second-largest
/// tier; shrinking steps everything down so the dark control underlay only
/// covers what it needs to.
pub fn mini_player_control_metrics(width: f32, height: f32) -> MiniPlayerControlMetrics {
    match mini_player_tier(width, height) {
        4 => MiniPlayerControlMetrics {
            nav_icon: 40,
            toggle_icon: 36,
            volume_icon: 26,
            heart_icon: 24,
            top_icon: 18,
            bar_pad_y: 10.0,
        },
        3 => MiniPlayerControlMetrics {
            nav_icon: 36,
            toggle_icon: 32,
            volume_icon: 24,
            heart_icon: 22,
            top_icon: 16,
            bar_pad_y: 10.0,
        },
        2 => MiniPlayerControlMetrics {
            nav_icon: 32,
            toggle_icon: 28,
            volume_icon: 22,
            heart_icon: 20,
            top_icon: 14,
            bar_pad_y: 8.0,
        },
        1 => MiniPlayerControlMetrics {
            nav_icon: 28,
            toggle_icon: 25,
            volume_icon: 20,
            heart_icon: 17,
            top_icon: 13,
            bar_pad_y: 7.0,
        },
        _ => MiniPlayerControlMetrics {
            nav_icon: 24,
            toggle_icon: 21,
            volume_icon: 18,
            heart_icon: 15,
            top_icon: 12,
            bar_pad_y: 6.0,
        },
    }
}

pub const MINI_TRACK_OVERLAY_DURATION: Duration = Duration::from_secs(4);
const MINI_TRACK_OVERLAY_FADE_IN: Duration = Duration::from_millis(450);
const MINI_TRACK_OVERLAY_FADE_OUT: Duration = Duration::from_millis(1200);
pub const MINI_ACTION_OVERLAY_DURATION: Duration = Duration::from_millis(1150);
const MINI_ACTION_OVERLAY_FADE_IN: Duration = Duration::from_millis(130);
const MINI_ACTION_OVERLAY_FADE_OUT: Duration = Duration::from_millis(380);

fn overlay_fade_alpha(
    elapsed: Duration,
    duration: Duration,
    fade_in: Duration,
    fade_out: Duration,
) -> Option<f32> {
    if elapsed >= duration {
        return None;
    }
    let secs = elapsed.as_secs_f32();
    let total = duration.as_secs_f32();
    let fade_in = fade_in.as_secs_f32().max(f32::EPSILON);
    let fade_out = fade_out.as_secs_f32().max(f32::EPSILON);
    if secs < fade_in {
        Some((secs / fade_in).clamp(0.0, 1.0))
    } else if secs > total - fade_out {
        Some(((total - secs) / fade_out).clamp(0.0, 1.0))
    } else {
        Some(1.0)
    }
}

/// Alpha for the centered mini-player track-change overlay: fades in, holds,
/// then fades out over the full 8-second lifetime.
pub fn mini_track_overlay_alpha(elapsed: Duration) -> Option<f32> {
    overlay_fade_alpha(
        elapsed,
        MINI_TRACK_OVERLAY_DURATION,
        MINI_TRACK_OVERLAY_FADE_IN,
        MINI_TRACK_OVERLAY_FADE_OUT,
    )
}

/// Alpha for the brief centered volume / play-pause feedback overlays.
pub fn mini_action_overlay_alpha(elapsed: Duration) -> Option<f32> {
    overlay_fade_alpha(
        elapsed,
        MINI_ACTION_OVERLAY_DURATION,
        MINI_ACTION_OVERLAY_FADE_IN,
        MINI_ACTION_OVERLAY_FADE_OUT,
    )
}

pub fn mini_player_view(state: &AppState) -> Element<'_, Message> {
    let display_track = state.display_track();
    let palette = state.cover_palette();
    let typo = mini_player_typography(state.mini_player_width, state.mini_player_height);
    let metrics = mini_player_control_metrics(state.mini_player_width, state.mini_player_height);

    let uses_warped_cover = matches!(
        state.mini_player_vis_mode,
        Some(MiniVisualizerMode::Ripples) | Some(MiniVisualizerMode::WaveTear)
    );
    let cover_handle = if uses_warped_cover {
        state
            .mini_vis_rippled_handle
            .clone()
            .or_else(|| {
                display_track.and_then(|t| {
                    state
                        .mini_player_cover
                        .as_ref()
                        .filter(|(id, v, _, _)| *id == t.id && *v == state.cover_cache_version)
                        .map(|(_, _, h, _)| h.clone())
                })
            })
            .or_else(|| state.get_display_cover())
            .unwrap_or_else(icons::placeholder_handle)
    } else {
        display_track
            .and_then(|t| {
                state
                    .mini_player_cover
                    .as_ref()
                    .filter(|(id, v, _, _)| *id == t.id && *v == state.cover_cache_version)
                    .map(|(_, _, h, _)| h.clone())
            })
            .or_else(|| state.get_display_cover())
            .unwrap_or_else(icons::placeholder_handle)
    };

    let art_layer = container(
        image(cover_handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced::ContentFit::Cover),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::base())),
        ..Default::default()
    });

    let mut layers = stack![art_layer];

    // Live Album-Art-Interactive Visualizer overlay for Bars & Aura
    // (Ripples warps the album art pixels directly in `art_layer`!)
    if let Some(vis_mode) = state.mini_player_vis_mode {
        if vis_mode != MiniVisualizerMode::Ripples {
            let vis_canvas = Canvas::new(MiniVisualizerCanvas {
                mode: vis_mode,
                palette,
                vis: state.mini_vis_state.clone(),
            })
            .width(Length::Fill)
            .height(Length::Fill);
            layers = layers.push(vis_canvas);
        }
    }

    // Centered feedback overlays (track change / volume / play-pause).
    // The latest action wins so two cards never stack in the middle, and while
    // one is visible it suppresses the normal hover controls until it finishes.
    let center_overlay_visible = {
        let track_feedback = state.mini_track_change_at.and_then(|started| {
            mini_track_overlay_alpha(started.elapsed()).map(|alpha| (started, alpha))
        });
        let volume_feedback = state.mini_volume_overlay_at.and_then(|started| {
            mini_action_overlay_alpha(started.elapsed()).map(|alpha| (started, alpha))
        });
        let play_pause_feedback = state.mini_play_pause_overlay_at.and_then(|(started, show_pause)| {
            mini_action_overlay_alpha(started.elapsed()).map(|alpha| (started, alpha, show_pause))
        });

        let mut latest_kind = 0u8; // 1 = play/pause, 2 = volume, 3 = track change
        let mut latest_at: Option<std::time::Instant> = None;
        for (at, kind) in [
            (play_pause_feedback.map(|(started, _, _)| started), 1u8),
            (volume_feedback.map(|(started, _)| started), 2u8),
            (track_feedback.map(|(started, _)| started), 3u8),
        ] {
            if let Some(at) = at {
                if latest_at.map(|current| at > current).unwrap_or(true) {
                    latest_at = Some(at);
                    latest_kind = kind;
                }
            }
        }
        let overlay_visible = match latest_kind {
            1 => play_pause_feedback
                .map(|(_, alpha, _)| alpha > 0.001)
                .unwrap_or(false),
            2 => volume_feedback
                .map(|(_, alpha)| alpha > 0.001)
                .unwrap_or(false),
            3 => display_track.is_some()
                && track_feedback
                    .map(|(_, alpha)| alpha > 0.001)
                    .unwrap_or(false),
            _ => false,
        };

        let overlay_card_style = move |alpha: f32, strong: bool| iced::widget::container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                0.02,
                0.03,
                0.06,
                if strong { 0.78 } else { 0.58 } * alpha,
            ))),
            border: iced::Border {
                color: theme::with_alpha(theme::overlay0(), 0.35 * alpha),
                width: 1.0,
                radius: 0.0.into(),
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35 * alpha),
                offset: [0.0, 4.0].into(),
                blur_radius: 16.0,
            },
            ..Default::default()
        };

        if latest_kind == 1 {
            if let Some((_, alpha, show_pause)) = play_pause_feedback {
                if alpha > 0.001 {
                    let icon = if show_pause { icons::ICON_PAUSE } else { icons::ICON_PLAY };
                    let icon_size = (state.mini_player_width.min(state.mini_player_height) * 0.22)
                        .clamp(42.0, 88.0)
                        .round() as u16;
                    let badge = container(
                        text(icon)
                            .font(icons::NERD_FONT_MONO)
                            .size(icon_size)
                            .color(Color::from_rgba(0.96, 0.96, 0.98, alpha)),
                    )
                    .padding([16, 18])
                    .style(move |_| overlay_card_style(alpha, false));
                    let centered = container(badge)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill);
                    layers = layers.push(centered);
                }
            }
        } else if latest_kind == 2 {
            if let Some((_, alpha)) = volume_feedback {
                if alpha > 0.001 {
                    let volume_pct = (state.volume * 100.0).round() as u32;
                    let pct_size = (state.mini_player_width.min(state.mini_player_height) * 0.15)
                        .clamp(26.0, 56.0)
                        .round();
                    let icon_size = (pct_size * 1.08).round() as u16;
                    let fg = Color::from_rgba(0.96, 0.96, 0.98, alpha);
                    let badge = container(
                        row![
                            text(icons::ICON_VOL_UP)
                                .font(icons::NERD_FONT_MONO)
                                .size(icon_size)
                                .color(fg),
                            Space::with_width(10),
                            text(format!("{volume_pct}%"))
                                .font(icons::ui_font_bold())
                                .size(pct_size)
                                .color(fg),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding(iced::Padding {
                        top: 12.0,
                        right: 20.0,
                        bottom: 12.0,
                        left: 20.0,
                    })
                    .style(move |_| overlay_card_style(alpha, false));
                    let centered = container(badge)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill);
                    layers = layers.push(centered);
                }
            }
        } else if latest_kind == 3 {
            if let (Some((_, alpha)), Some(track)) = (track_feedback, display_track) {
                if alpha > 0.001 {
                    let title_str = if track.title.trim().is_empty() {
                        "Unknown Title".to_string()
                    } else {
                        track.title.clone()
                    };
                    let artist_str = if track.artist.trim().is_empty() {
                        "Unknown Artist".to_string()
                    } else {
                        track.artist.clone()
                    };
                    let title_color = Color::from_rgba(0.96, 0.96, 0.98, alpha);
                    let artist_color = Color::from_rgba(0.92, 0.92, 0.96, 0.82 * alpha);

                    let divider = container(Space::new(Length::Fill, Length::Fixed(1.0)))
                        .width(Length::Fill)
                        .style(move |_| iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::with_alpha(
                                theme::accent(),
                                0.55 * alpha,
                            ))),
                            ..Default::default()
                        });

                    let card_width = (state.mini_player_width - 36.0).clamp(140.0, 320.0);
                    let card = container(
                        column![
                            text(title_str.clone())
                                .font(icons::ui_font_for_bold(&title_str))
                                .shaping(icons::shaping_for(&title_str))
                                .size(typo.title)
                                .color(title_color)
                                .align_x(iced::alignment::Horizontal::Center)
                                .width(Length::Fill)
                                .wrapping(text::Wrapping::Word),
                            divider,
                            text(artist_str.clone())
                                .font(icons::ui_font_for(&artist_str))
                                .shaping(icons::shaping_for(&artist_str))
                                .size(typo.artist)
                                .color(artist_color)
                                .align_x(iced::alignment::Horizontal::Center)
                                .width(Length::Fill)
                                .wrapping(text::Wrapping::Word),
                        ]
                        .spacing(8)
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                    )
                    .width(Length::Fixed(card_width))
                    .padding(iced::Padding {
                        top: 14.0,
                        right: 16.0,
                        bottom: 14.0,
                        left: 16.0,
                    })
                    .style(move |_| overlay_card_style(alpha, true));

                    let centered = container(card)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill);
                    layers = layers.push(centered);
                }
            }
        }
        overlay_visible
    };

    if state.mini_player_hovered && !center_overlay_visible {
        let fg_light = Color::from_rgb(0.96, 0.96, 0.98);
        let fg_muted = Color::from_rgba(0.92, 0.92, 0.96, 0.78);

        let (title_str, artist_str) = match display_track {
            Some(t) => (t.title.clone(), t.artist.clone()),
            None => ("omaTUNES".to_string(), "Nothing playing".to_string()),
        };

        // Top-right Icon-Only Visualizer Toggle / Mode Cycle Button (click cycles Off -> Bars -> Aura -> Ripples -> Off, right-click turns Off)
        let vis_active = state.mini_player_vis_mode.is_some();
        let vis_accent = if vis_active { theme::accent() } else { fg_light };
        let vis_tip = state
            .mini_player_vis_mode
            .map(|m| m.tooltip_label())
            .unwrap_or("Enable Album Visualizer (Bars / Aura / Ripples)");

        let vis_icon_size = ((metrics.top_icon as f32) * 1.3).round() as u16;
        let vis_btn_inner = button(
            text(icons::ICON_VISUALIZER)
                .font(icons::NERD_FONT_MONO)
                .size(vis_icon_size)
                .color(vis_accent),
        )
        .on_press(Message::CycleMiniPlayerVisualizer)
        .padding([6, 9])
        .style(move |_, status| {
            let hovered = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: if hovered {
                    Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35)))
                } else {
                    None
                },
                text_color: vis_accent,
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });

        let vis_btn = tooltip(
            mouse_area(vis_btn_inner).on_right_press(Message::DisableMiniPlayerVisualizer),
            container(
                text(vis_tip)
                    .size(11)
                    .font(icons::ui_font())
                    .color(theme::text()),
            )
            .padding([4, 8])
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                border: iced::Border {
                    color: theme::overlay0(),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }),
            tooltip::Position::Bottom,
        );

        let close_btn = button(
            text(icons::ICON_TIMES)
                .font(icons::NERD_FONT_MONO)
                .size(metrics.top_icon.saturating_sub(1).max(11))
                .color(fg_light),
        )
        .on_press(Message::CloseMiniPlayer)
        .padding([5, 8])
        .style(move |_, status| {
            let hovered = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if hovered {
                    Color::from_rgba(0.0, 0.0, 0.0, 0.65)
                } else {
                    Color::from_rgba(0.0, 0.0, 0.0, 0.35)
                })),
                text_color: if hovered { theme::red() } else { fg_light },
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });

        let heart_btn: Element<'_, Message> = if let Some(track) = display_track {
            let is_liked = track.liked;
            let like_color = if is_liked { theme::red() } else { fg_muted };
            tooltip(
                button(
                    text(icons::ICON_HEART)
                        .font(icons::NERD_FONT_MONO)
                        .size(metrics.heart_icon)
                        .color(like_color),
                )
                .on_press(Message::ToggleLikeTrack(track.clone()))
                .style(iced::widget::button::text)
                .padding([2, 4]),
                container(
                    text(if is_liked { "Unlike" } else { "Like" })
                        .size(11)
                        .font(icons::ui_font())
                        .color(theme::text()),
                )
                .padding([4, 8])
                .style(|_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::surface0())),
                    border: iced::Border {
                        color: theme::overlay0(),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }),
                tooltip::Position::Bottom,
            )
            .into()
        } else {
            Space::with_width(0).into()
        };

        let top_bar = container(
            row![
                column![
                    row![
                        text(title_str.clone())
                            .font(icons::ui_font_for_bold(&title_str))
                            .shaping(icons::shaping_for(&title_str))
                            .size(typo.title)
                            .color(fg_light),
                        Space::with_width(8),
                        heart_btn,
                    ]
                    .align_y(Alignment::Center),
                    text(artist_str.clone())
                        .font(icons::ui_font_for(&artist_str))
                        .shaping(icons::shaping_for(&artist_str))
                        .size(typo.artist)
                        .color(fg_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                Space::with_width(8),
                row![vis_btn, close_btn].spacing(6).align_y(Alignment::Center),
            ]
            .align_y(Alignment::Start),
        )
        .width(Length::Fill)
        .padding(iced::Padding {
            top: metrics.bar_pad_y,
            right: 12.0,
            bottom: metrics.bar_pad_y,
            left: 12.0,
        })
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.66))),
            ..Default::default()
        });

        let mini_w = state.mini_player_width.max(1.0);
        let mini_h = state.mini_player_height.max(1.0);
        let dense = mini_w < 260.0;
        let pad_x = if dense { 6.0 } else if mini_w < 330.0 { 8.0 } else { 12.0 };
        let controls = crate::ui::components::controls::playback_controls_mini(
            &state.playback_state,
            state.shuffle,
            state.repeat,
            dense,
            metrics.nav_icon,
            metrics.toggle_icon,
        );

        let volume_open = state.mini_volume_popover_open;
        let volume_btn = button(
            text(icons::ICON_VOL_UP)
                .font(icons::NERD_FONT_MONO)
                .color(if volume_open { theme::accent() } else { fg_muted })
                .size(metrics.volume_icon),
        )
        .on_press(Message::ToggleMiniVolumePopover)
        .style(iced::widget::button::text)
        .padding([8, 6]);

        let controls_height = f32::from(metrics.nav_icon) * 1.3 + 16.0;
        let controls_row: Element<'_, Message> = container(
            stack![
                container(controls)
                    .width(Length::Fill)
                    .height(Length::Shrink)
                    .center_x(Length::Fill),
                container(volume_btn)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(iced::alignment::Vertical::Center),
            ],
        )
        .width(Length::Fill)
        .into();

        let duration = state.duration;
        let progress = if duration.is_zero() {
            0.0
        } else {
            (state.position.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0)
        };
        let fmt_dur = |d: Duration| {
            let s = d.as_secs();
            format!("{}:{:02}", s / 60, s % 60)
        };

        let timeline_row = row![
            text(fmt_dur(state.position)).size(typo.time).color(fg_muted),
            slider(0.0..=1.0f64, progress, move |v| {
                Message::Seek(Duration::from_secs_f64(v * duration.as_secs_f64()))
            })
            .step(0.001)
            .width(Length::Fill),
            text(fmt_dur(duration)).size(typo.time).color(fg_muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let bottom_bar = container(
            column![
                controls_row,
                timeline_row,
            ]
            .spacing(8)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .padding(iced::Padding {
            top: metrics.bar_pad_y,
            right: pad_x,
            bottom: metrics.bar_pad_y,
            left: pad_x,
        })
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.70))),
            ..Default::default()
        });

        // Transparent overlay: only the top and bottom bars darken the artwork,
        // exactly as much as the title and controls need.
        let overlay = container(
            column![
                top_bar,
                Space::with_height(Length::Fill),
                bottom_bar,
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill);

        layers = layers.push(overlay);

        // Click-to-open vertical volume popover anchored above the volume button.
        // A full-window transparent dismiss layer sits below the panel, so any
        // click away (including on the volume button again) closes it.
        if volume_open {
            let timeline_h = (typo.time * 1.35).max(16.0);
            let bottom_bar_height =
                2.0 * metrics.bar_pad_y + controls_height + 8.0 + timeline_h;
            let popover_bottom = bottom_bar_height + 8.0;
            let volume_pct = (state.volume * 100.0).round() as u32;
            let panel_height = (mini_h - popover_bottom - 48.0).clamp(76.0, 150.0);
            let slider_h = (panel_height - 36.0).max(40.0);
            let volume_panel: Element<'_, Message> = container(
                column![
                    text(format!("{volume_pct}%"))
                        .size(11)
                        .font(icons::ui_font_bold())
                        .color(fg_light),
                    vertical_slider(0.0..=1.0f32, state.volume, Message::VolumeChanged)
                        .step(0.01_f32)
                        .width(20.0)
                        .height(Length::Fixed(slider_h)),
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .padding([8, 8])
            .style(|_: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(0.04, 0.04, 0.07, 0.94))),
                border: iced::Border {
                    color: theme::with_alpha(theme::accent(), 0.60),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                    offset: [0.0, 4.0].into(),
                    blur_radius: 12.0,
                },
                ..Default::default()
            })
            .into();

            let dismiss_layer: Element<'_, Message> = mouse_area(
                container(Space::new(Length::Fill, Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .on_press(Message::CloseMiniVolumePopover)
            .into();
            layers = layers.push(dismiss_layer);

            let popover_panel = mouse_area(volume_panel).on_press(Message::Noop);
            let popover_layer: Element<'_, Message> = container(popover_panel)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(iced::Padding {
                    top: 0.0,
                    right: pad_x,
                    bottom: popover_bottom,
                    left: 0.0,
                })
                .into();
            layers = layers.push(popover_layer);
        }
    }

    mouse_area(layers)
        .on_press(Message::PlayPause)
        .on_enter(Message::MiniPlayerHover(true))
        .on_exit(Message::MiniPlayerHover(false))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_solid_png(r: u8, g: u8, b: u8) -> Vec<u8> {
        let img = ::image::RgbImage::from_pixel(64, 64, ::image::Rgb([r, g, b]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, ::image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn extract_cover_palette_detects_light_dark_and_vibrant_pigments() {
        let white_png = encode_solid_png(248, 248, 248);
        let wp = extract_cover_palette(&white_png);
        assert!(wp.is_overall_light);
        assert!(wp.top_left_light);
        assert!(wp.top_right_light);
        assert!(wp.bottom_right_light);

        let dark_png = encode_solid_png(16, 18, 24);
        let dp = extract_cover_palette(&dark_png);
        assert!(!dp.is_overall_light);
        assert!(!dp.top_left_light);
        assert!(!dp.top_right_light);
        assert!(!dp.bottom_right_light);

        let teal_png = encode_solid_png(28, 178, 168);
        let tp = extract_cover_palette(&teal_png);
        assert!(tp.primary.g > tp.primary.r);
        assert!(tp.primary.b > tp.primary.r);
    }

    #[test]
    fn mini_visualizer_mode_cycles_cleanly() {
        assert_eq!(MiniVisualizerMode::next(None), Some(MiniVisualizerMode::Bars));
        assert_eq!(MiniVisualizerMode::next(Some(MiniVisualizerMode::Bars)), Some(MiniVisualizerMode::Aura));
        assert_eq!(MiniVisualizerMode::next(Some(MiniVisualizerMode::Aura)), Some(MiniVisualizerMode::Ripples));
        assert_eq!(MiniVisualizerMode::next(Some(MiniVisualizerMode::Ripples)), Some(MiniVisualizerMode::WaveTear));
        assert_eq!(MiniVisualizerMode::next(Some(MiniVisualizerMode::WaveTear)), None);
    }

    #[test]
    fn mini_player_typography_steps_between_five_tiers() {
        // Default 360px window keeps the historical 24/19 pairing: the second-biggest tier.
        let default_tier = mini_player_typography(360.0, 360.0);
        assert_eq!(default_tier, MiniPlayerTypography { title: 24.0, artist: 19.0, time: 11.0 });

        // One tier above unlocks only when the window grows past 460px.
        let biggest = mini_player_typography(480.0, 480.0);
        assert_eq!(biggest, MiniPlayerTypography { title: 28.0, artist: 22.0, time: 12.0 });

        // Shrinking knocks down one tier at a time, proportionally.
        let mut previous = 0.0;
        for size in [220.0, 270.0, 330.0, 360.0, 480.0] {
            let tier = mini_player_typography(size, size);
            assert!(tier.title >= previous, "title must grow monotonically with window size");
            assert!(tier.artist < tier.title, "artist tier must stay proportionally below title");
            previous = tier.title;
        }
        assert_eq!(mini_player_typography(220.0, 220.0).title, 15.0);
        // Smaller dimension drives the tier (a short wide window stays compact).
        assert_eq!(mini_player_typography(600.0, 280.0).title, 18.0);
    }

    #[test]
    fn mini_player_icon_metrics_scale_with_typography_tiers() {
        let default_metrics = mini_player_control_metrics(360.0, 360.0);
        assert_eq!(default_metrics.nav_icon, 36);
        assert_eq!(default_metrics.toggle_icon, 32);
        assert_eq!(default_metrics.volume_icon, 24);
        assert_eq!(default_metrics.bar_pad_y, 10.0);

        let biggest = mini_player_control_metrics(480.0, 480.0);
        assert_eq!(biggest.nav_icon, 40);
        assert_eq!(biggest.toggle_icon, 36);

        let tiny = mini_player_control_metrics(220.0, 220.0);
        assert_eq!(tiny.nav_icon, 24);
        assert_eq!(tiny.bar_pad_y, 6.0);
        assert!(tiny.nav_icon < default_metrics.nav_icon);
        assert!(tiny.bar_pad_y < default_metrics.bar_pad_y);

        let mut previous_nav = 0;
        for size in [220.0, 270.0, 330.0, 360.0, 480.0] {
            let m = mini_player_control_metrics(size, size);
            assert!(m.nav_icon >= previous_nav);
            assert!(m.toggle_icon < m.nav_icon);
            assert!(m.volume_icon < m.toggle_icon);
            previous_nav = m.nav_icon;
        }
    }

    #[test]
    fn mini_track_overlay_fades_in_holds_and_fades_out_for_four_seconds() {
        assert_eq!(mini_track_overlay_alpha(Duration::ZERO), Some(0.0));
        let mid_fade_in = mini_track_overlay_alpha(MINI_TRACK_OVERLAY_FADE_IN / 2).unwrap();
        assert!((mid_fade_in - 0.5).abs() < 0.02);
        assert_eq!(mini_track_overlay_alpha(Duration::from_secs(2)), Some(1.0));
        let mid_fade_out = mini_track_overlay_alpha(
            MINI_TRACK_OVERLAY_DURATION - MINI_TRACK_OVERLAY_FADE_OUT / 2,
        )
        .unwrap();
        assert!((mid_fade_out - 0.5).abs() < 0.02);
        assert!(mini_track_overlay_alpha(MINI_TRACK_OVERLAY_DURATION - Duration::from_millis(10)).unwrap() < 0.05);
        assert_eq!(mini_track_overlay_alpha(MINI_TRACK_OVERLAY_DURATION), None);
        assert_eq!(mini_track_overlay_alpha(Duration::from_secs(5)), None);
    }

    #[test]
    fn mini_action_overlay_alpha_fades_in_and_out_briefly() {
        assert_eq!(mini_action_overlay_alpha(Duration::ZERO), Some(0.0));
        let mid_fade_in = mini_action_overlay_alpha(MINI_ACTION_OVERLAY_FADE_IN / 2).unwrap();
        assert!((mid_fade_in - 0.5).abs() < 0.02);
        assert_eq!(mini_action_overlay_alpha(Duration::from_millis(500)), Some(1.0));
        let mid_fade_out = mini_action_overlay_alpha(
            MINI_ACTION_OVERLAY_DURATION - MINI_ACTION_OVERLAY_FADE_OUT / 2,
        )
        .unwrap();
        assert!((mid_fade_out - 0.5).abs() < 0.02);
        assert_eq!(mini_action_overlay_alpha(MINI_ACTION_OVERLAY_DURATION), None);
    }

    #[test]
    fn mini_vis_runtime_triggers_ripples_on_bass_transient() {
        let mut vis = MiniVisRuntimeState::default();
        let silence = [0.0f32; crate::audio::spectrum::NUM_BANDS];
        vis.step(&silence, 1.0, true);
        assert!(vis.ripples.is_empty());

        let mut kick = [0.0f32; crate::audio::spectrum::NUM_BANDS];
        for b in kick.iter_mut().take(24) {
            *b = 0.9;
        }
        vis.step(&kick, 1.0, true);
        assert!(!vis.ripples.is_empty(), "strong bass transient should spawn a shockwave ripple");
    }

    #[test]
    fn audio_tech_info_formats_lossless_and_lossy_cleanly() {
        let flac = AudioTechInfo {
            format: "FLAC".into(),
            bitrate_kbps: Some(1050),
            sample_rate_hz: Some(96000),
            bit_depth: Some(24),
            channels: Some(2),
        };
        assert_eq!(flac.summary(), "FLAC · 24-bit / 96 kHz · Stereo");

        let mp3 = AudioTechInfo {
            format: "MP3".into(),
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(44100),
            bit_depth: None,
            channels: Some(2),
        };
        assert_eq!(mp3.summary(), "MP3 · 320 kbps · 44.1 kHz · Stereo");
    }
}
