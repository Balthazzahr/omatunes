use std::collections::HashMap;
use iced::widget::{column, container, image, row, text, Space, button, slider, mouse_area, stack, scrollable, tooltip, text_input};
use iced::{Alignment, Element, Length};

use crate::app::{AppState, Message, MIN_VOLUME_SLIDER_WIDTH, MAX_VOLUME_SLIDER_WIDTH, PLAYER_FIXED_WIDTH};
use crate::audio::PlaybackState;
use crate::ui::components::progress;
use crate::ui::{icons, theme};

fn period_label_localized(label: &str) -> &'static str {
    match label {
        "Today" => crate::locale::t("Today"),
        "This Week" => crate::locale::t("This Week"),
        "This Month" => crate::locale::t("This Month"),
        "This Year" => crate::locale::t("This Year"),
        _ => crate::locale::t("All-Time"),
    }
}

pub fn view(state: &AppState) -> Element<'_, Message> {
    // 1. Determine which track to display (active track or selected track as queue fallback)
    let is_playing_or_paused = !matches!(state.playback_state, PlaybackState::Stopped);
    let (display_track, is_queued) = if is_playing_or_paused {
        (state.current_track.as_ref(), false)
    } else {
        (state.selected_track.as_ref(), state.selected_track.is_some())
    };

    let track_info: Element<Message> = if let Some(track) = display_track {
        let title_style = if is_queued {
            theme::subtext()
        } else {
            theme::text()
        };

        let title_text = track.title.clone();

        let song_btn = button(
            text(title_text.clone())
                .color(title_style)
                .size(24)
                .font(icons::ui_font_for_bold(&title_text))
        )
        .on_press(Message::FocusSongName)
        .style(iced::widget::button::text)
        .padding(0);

        let artist_btn = button(
            text(&track.artist)
                .color(theme::subtext())
                .size(16)
                .font(icons::ui_font_for(&track.artist))
        )
        .on_press(Message::FocusArtistName)
        .style(iced::widget::button::text)
        .padding(0);

        let artist_badge: Element<'_, Message> = if state.show_achievements_in_ui() {
            if let Some(a) = crate::stats::get_highest_achievement("Artist", &track.artist) {
                row![
                    Space::with_width(6),
                    image(iced::widget::image::Handle::from_bytes(crate::ui::icons::get_award_image_bytes("All-Time", &a.tier).to_vec()))
                        .width(Length::Fixed(14.0))
                        .height(Length::Fixed(14.0)),
                ].into()
            } else {
                Space::with_width(0).into()
            }
        } else {
            Space::with_width(0).into()
        };

        let artist_row = row![
            artist_btn,
            artist_badge,
        ].align_y(Alignment::Center);

        let album_label = track.album.clone();
        let album_btn = button(
            text(album_label.clone())
                .color(theme::subtext())
                .size(16)
                .font(icons::ui_font_for(&album_label))
        )
        .on_press(Message::FocusAlbumName)
        .style(iced::widget::button::text)
        .padding(0);

        let album_badge: Element<'_, Message> = if state.show_achievements_in_ui() {
            if let Some(a) = crate::stats::get_highest_achievement("Album", &track.album) {
                row![
                    Space::with_width(6),
                    image(iced::widget::image::Handle::from_bytes(crate::ui::icons::get_award_image_bytes("All-Time", &a.tier).to_vec()))
                        .width(Length::Fixed(14.0))
                        .height(Length::Fixed(14.0)),
                ].into()
            } else {
                Space::with_width(0).into()
            }
        } else {
            Space::with_width(0).into()
        };

        let album_row = row![
            album_btn,
            album_badge,
        ].align_y(Alignment::Center);

        column![
            artist_row,
            song_btn,
            album_row,
        ]
        .spacing(4)
        .into()
    } else {
        column![
            text(crate::locale::t("No track")).color(theme::overlay0()).size(16),
        ]
        .into()
    };

    // Cover art scales with player height resize split
    let cover_size = state.player_height - 32.0;

    // Album cover (Click returns to active source)
    let cover_art: Element<Message> = if let Some(handle) = state.get_display_cover() {
        image(handle)
            .width(cover_size as u16)
            .height(cover_size as u16)
            .content_fit(iced::ContentFit::Cover)
            .into()
    } else {
        let note_bytes = include_bytes!("../../../assets/OmaTUNES NOTE.png");
        let handle = iced::widget::image::Handle::from_bytes(note_bytes.to_vec());
        container(
            image(handle)
                .width(cover_size as u16)
                .height(cover_size as u16)
                .content_fit(iced::ContentFit::Cover)
        )
        .width(cover_size)
        .height(cover_size)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(theme::card)
        .into()
    };

    let cover = button(cover_art)
        .on_press(Message::ReturnToActiveSource)
        .style(iced::widget::button::text)
        .padding(0);

    let player_width = state.window_width;
    let vol_slider_width = (player_width - PLAYER_FIXED_WIDTH).clamp(MIN_VOLUME_SLIDER_WIDTH, MAX_VOLUME_SLIDER_WIDTH);

    // Right-aligned volume control
    let vol_slider = slider(0.0..=1.0f32, state.volume, Message::VolumeChanged)
        .step(0.01_f32)
        .width(vol_slider_width);

    let vol_percent = (state.volume * 100.0).round() as u32;
    let vol_tooltip_text = format!("{}%", vol_percent);

    let vol_slider_with_tooltip = tooltip(vol_slider, text(vol_tooltip_text), iced::widget::tooltip::Position::Top)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

    let volume_control = row![
        text(icons::ICON_VOL_UP)
            .font(icons::NERD_FONT_MONO)
            .color(theme::subtext())
            .size(24),
        Space::with_width(8),
        vol_slider_with_tooltip,
    ]
    .align_y(Alignment::Center)
    .padding([0, 16]);

    let playback_ctrls = crate::ui::components::controls::playback_controls(
        &state.playback_state,
        state.shuffle,
        state.repeat,
        display_track.map(|t| t.liked),
        display_track,
    );

    let bottom_row = row![
        playback_ctrls,
        Space::with_width(Length::Fill),
        volume_control,
    ]
    .align_y(Alignment::Center);

    let player_row = row![
        cover,
        Space::with_width(16),
        column![
            track_info,
            Space::with_height(12),
            progress::progress_bar(state.position, state.duration),
            Space::with_height(8),
            bottom_row,
        ]
        .width(Length::Fill)
        .spacing(0),
    ]
    .spacing(0)
    .align_y(Alignment::Center)
    .padding(16);

    let player_container = container(player_row)
        .style(theme::player_panel)
        .width(Length::Fill)
        .height(Length::Fixed(state.player_height));

    let vol_step = crate::config::get().volume_step;

    let player_with_scroll = mouse_area(player_container)
        .on_scroll(move |delta| {
            match delta {
                iced::mouse::ScrollDelta::Lines { y, .. } | iced::mouse::ScrollDelta::Pixels { y, .. } => {
                    if y > 0.0 {
                        Message::VolumeStep(vol_step)
                    } else if y < 0.0 {
                        Message::VolumeStep(-vol_step)
                    } else {
                        Message::VolumeStep(0.0)
                    }
                }
            }
        });

    player_with_scroll.into()
}

pub fn period_breakdown_view(state: &crate::app::AppState) -> Element<'_, Message> {
    let breakdown = match &state.show_period_breakdown {
        Some(b) => b,
        None => return Space::with_width(0).into(),
    };
    let active_period = state.breakdown_period_idx;

    let format_hours = |mins: f64| -> String {
        let total_secs = (mins * 60.0) as u64;
        let h = total_secs / 3600;
        let m = (total_secs % 3600) / 60;
        if h > 0 {
            format!("{h}h {m}m")
        } else {
            format!("{m}m")
        }
    };

    let format_header_time = |mins: f64| -> String {
        let total_secs = (mins * 60.0) as u64;
        let h = total_secs / 3600;
        let m = (total_secs % 3600) / 60;
        if h > 0 {
            let hour_label = crate::locale::t(if h == 1 { "hour" } else { "hours" });
            crate::locale::tf("{hours} {hour} {minutes} Mins", &[
                ("hours", &h.to_string()),
                ("hour", hour_label),
                ("minutes", &m.to_string()),
            ])
        } else {
            crate::locale::tf("{minutes} Mins", &[("minutes", &m.to_string())])
        }
    };

    let period_tabs_data = [
        (crate::ui::icons::ICON_CALENDAR_DAY, crate::locale::t("Day")),
        (crate::ui::icons::ICON_CALENDAR_WEEK, crate::locale::t("Week")),
        (crate::ui::icons::ICON_CALENDAR_MONTH_FA, crate::locale::t("Month")),
        (crate::ui::icons::ICON_CALENDAR_YEAR, crate::locale::t("Year")),
        (crate::ui::icons::ICON_ALL_TIME, crate::locale::t("All-Time")),
    ];

    let mut period_tabs = row![].spacing(8).align_y(Alignment::Center);
    for (i, (icon, label)) in period_tabs_data.iter().enumerate() {
        let is_active = i == active_period;
        let tab_content = row![
            text(*icon)
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(20)
                .color(if is_active { theme::accent() } else { theme::subtext() }),
            Space::with_width(6),
            text(*label)
                .font(crate::ui::icons::ui_font_bold())
                .size(18)
                .color(if is_active { theme::accent() } else { theme::subtext() }),
        ]
        .spacing(0)
        .align_y(Alignment::Center);

        let tab_btn = button(tab_content)
            .on_press(Message::ShowPeriodBreakdown(i))
            .padding([8, 16])
            .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                iced::widget::button::Style {
                    background: if is_active || is_hovered {
                        Some(iced::Background::Color(theme::surface0()))
                    } else {
                        None
                    },
                    text_color: if is_active {
                        theme::accent()
                    } else if is_hovered {
                        theme::text()
                    } else {
                        theme::subtext()
                    },
                    border: iced::Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            });
        period_tabs = period_tabs.push(tab_btn);
    }

    let close_btn = button(
        text("\u{f00d}")
            .font(crate::ui::icons::NERD_FONT_MONO)
            .size(18)
    )
    .on_press(Message::ClosePeriodBreakdown)
    .padding(6)
    .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
        let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
        iced::widget::button::Style {
            background: if is_hovered { Some(iced::Background::Color(theme::surface0())) } else { None },
            text_color: if is_hovered { theme::accent() } else { theme::subtext() },
            border: iced::Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    });

    let text_size: u16 = 17;
    let small_size: u16 = 16;

    fn build_col<'a>(
        title: &'a str,
        icon_char: char,
        items: &'a [(String, f64, u32)],
        format_hours: &impl Fn(f64) -> String,
        text_size: u16,
        small_size: u16,
        make_on_press: impl Fn(String) -> Message + 'a,
        is_all_time: bool,
        rank_changes: Option<&std::collections::HashMap<String, crate::stats::RankChange>>,
        viewed_changes: Option<&std::collections::HashSet<String>>,
    ) -> Element<'a, Message> {
        use iced::Color;

        let mut col = column![
            text(title)
                .font(crate::ui::icons::ui_font_bold())
                .size(text_size)
                .color(theme::subtext()),
            Space::with_height(6),
        ]
        .spacing(6)
        .width(Length::FillPortion(1));

        if items.is_empty() {
            col = col.push(
                text(crate::locale::t("No data yet"))
                    .font(crate::ui::icons::ui_font())
                    .size(small_size)
                    .color(theme::overlay0())
            );
        } else {
            let dim_color = theme::lerp_color(theme::mantle(), theme::text(), 0.65);

            for (i, (name, mins, count)) in items.iter().enumerate() {
                let rank = i + 1;

                if i == 10 {
                    col = col.push(
                        container(Space::new(Length::Fill, Length::Fixed(1.0)))
                            .style(|_| iced::widget::container::Style {
                                background: Some(iced::Background::Color(theme::surface0())),
                                ..Default::default()
                            })
                            .height(1.0)
                            .width(Length::Fill)
                    );
                }

                let mut arrow_color = None;
                if is_all_time {
                    if let Some(changes) = rank_changes {
                        if let Some(change) = changes.get(name) {
                            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                            let is_unviewed = viewed_changes.map(|set| !set.contains(name)).unwrap_or(true);
                            if change.date == today && is_unviewed {
                                if change.direction == "up" {
                                    arrow_color = Some(theme::green());
                                } else if change.direction == "down" {
                                    arrow_color = Some(theme::red());
                                }
                            }
                        }
                    }
                }

                let rank_color = if let Some(col) = arrow_color {
                    col
                } else if rank == 1 {
                    Color::from_rgb(0.98, 0.80, 0.28)
                } else if rank == 2 {
                    Color::from_rgb(0.70, 0.70, 0.70)
                } else if rank == 3 {
                    Color::from_rgb(0.80, 0.52, 0.25)
                } else if rank > 10 {
                    dim_color
                } else {
                    theme::subtext()
                };

                let name_color: iced::Color = if let Some(col) = arrow_color {
                    col
                } else if rank <= 3 {
                    rank_color
                } else if rank > 10 {
                    dim_color
                } else {
                    theme::text()
                };

                let sub_color = if rank > 10 {
                    dim_color
                } else {
                    theme::subtext()
                };

                let mut rank_row = row![
                    text(format!("{:>2}", rank))
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .size(text_size)
                        .color(rank_color)
                ]
                .spacing(2)
                .align_y(Alignment::Center);

                if let Some(col) = arrow_color {
                    let arrow_char = if rank_changes.unwrap().get(name).unwrap().direction == "up" {
                        "\u{f062}"
                    } else {
                        "\u{f063}"
                    };
                    rank_row = rank_row.push(
                        text(arrow_char)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .size(text_size - 4)
                            .color(col)
                    );
                }

                let display_name = if name.chars().count() > 28 {
                    let truncated: String = name.chars().take(25).collect();
                    format!("{}...", truncated)
                } else {
                    name.clone()
                };

                let name_btn = button(
                    row![
                        rank_row,
                        Space::with_width(6),
                        text(icon_char)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .size(text_size)
                            .color(name_color),
                        Space::with_width(4),
                        text(display_name.clone())
                            .font(crate::ui::icons::ui_font_for(&display_name))
                            .size(text_size)
                            .color(name_color)
                            .width(Length::Fill),
                    ]
                    .spacing(0)
                    .align_y(Alignment::Start)
                    .width(Length::Fill),
                )
                .on_press(make_on_press(name.clone()))
                .padding(0)
                .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                    let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                    iced::widget::button::Style {
                        background: None,
                        text_color: if is_hovered { theme::accent() } else { name_color },
                        border: iced::Border::default(),
                        ..Default::default()
                    }
                });

                let row_item = row![
                    name_btn.width(Length::Fill),
                    text(format!("({})", count))
                        .font(crate::ui::icons::ui_font())
                        .size(small_size)
                        .color(sub_color),
                    Space::with_width(8),
                    text(format_hours(*mins))
                        .font(crate::ui::icons::ui_font_bold())
                        .size(text_size)
                        .color(sub_color)
                        .align_x(iced::alignment::Horizontal::Right),
                ]
                .spacing(4)
                .align_y(Alignment::Start);
                col = col.push(row_item);
            }
        }
        col.into()
    }

    let sep = || -> Element<'_, Message> {
        container(Space::with_width(0))
            .width(1)
            .height(Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                ..Default::default()
            })
            .into()
    };

    let is_all_time = breakdown.period_label == "All-Time";
    let (artist_changes, album_changes, genre_changes, viewed_changes) = if is_all_time {
        let (ac, alc, gc, vc) = crate::stats::get(|db| {
            (
                db.artist_rank_changes.clone(),
                db.album_rank_changes.clone(),
                db.genre_rank_changes.clone(),
                db.viewed_rank_changes.clone(),
            )
        });
        (Some(ac), Some(alc), Some(gc), Some(vc))
    } else {
        (None, None, None, None)
    };

    let tables = row![
        Space::with_width(12),
        build_col(crate::locale::t("Artist"), '\u{f4ff}', &breakdown.artist_minutes, &format_hours, text_size, small_size, |name| Message::SelectArtistFromBreakdown(name), is_all_time, artist_changes.as_ref(), viewed_changes.as_ref()),
        Space::with_width(12),
        sep(),
        Space::with_width(12),
        build_col(crate::locale::t("Album"), '\u{e271}', &breakdown.album_minutes, &format_hours, text_size, small_size, |name| Message::SelectAlbumFromBreakdown(name), is_all_time, album_changes.as_ref(), viewed_changes.as_ref()),
        Space::with_width(12),
        sep(),
        Space::with_width(12),
        build_col(crate::locale::t("Genre"), '\u{f02b}', &breakdown.genre_minutes, &format_hours, text_size, small_size, |name| Message::SelectGenreFromBreakdown(name), is_all_time, genre_changes.as_ref(), viewed_changes.as_ref()),
        Space::with_width(12),
    ]
    .spacing(0)
    .width(Length::Fill);

    let tab_selector = row![
        button(
            text(crate::locale::t("Leaderboards"))
                .font(crate::ui::icons::ui_font_bold())
                .size(20)
        )
        .on_press(Message::SelectStatsModalTab(crate::app::StatsModalTab::Leaderboard))
        .padding([4, 12])
        .style(|_, status| {
            let is_active = state.stats_modal_tab == crate::app::StatsModalTab::Leaderboard;
            let is_hovered = status == iced::widget::button::Status::Hovered;
            iced::widget::button::Style {
                background: if is_active { Some(iced::Background::Color(theme::surface0())) } else { None },
                text_color: if is_active { theme::accent() } else if is_hovered { theme::text() } else { theme::subtext() },
                border: iced::Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            }
        }),
        Space::with_width(12),
        button(
            text(crate::locale::t("Achievements"))
                .font(crate::ui::icons::ui_font_bold())
                .size(20)
        )
        .on_press(Message::SelectStatsModalTab(crate::app::StatsModalTab::Achievements))
        .padding([4, 12])
        .style(|_, status| {
            let is_active = state.stats_modal_tab == crate::app::StatsModalTab::Achievements;
            let is_hovered = status == iced::widget::button::Status::Hovered;
            iced::widget::button::Style {
                background: if is_active { Some(iced::Background::Color(theme::surface0())) } else { None },
                text_color: if is_active { theme::accent() } else if is_hovered { theme::text() } else { theme::subtext() },
                border: iced::Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            }
        }),
    ].align_y(Alignment::Center);

    let main_body: Element<'_, Message> = if state.stats_modal_tab == crate::app::StatsModalTab::Leaderboard {
        column![
            row![
                Space::with_width(Length::Fill),
                period_tabs,
                Space::with_width(Length::Fill),
            ]
            .align_y(Alignment::Center),
            Space::with_height(16),
            row![
                Space::with_width(Length::Fill),
                text(period_label_localized(&breakdown.period_label))
                    .font(crate::ui::icons::ui_font_bold())
                    .size(15)
                    .color(theme::accent()),
                text(" - ")
                    .font(crate::ui::icons::ui_font_bold())
                    .size(15)
                    .color(theme::subtext()),
                text(crate::locale::tf("{n} Tracks | {time} played", &[
                    ("n", &breakdown.total_plays.to_string()),
                    ("time", &format_header_time(breakdown.total_minutes)),
                ]))
                    .font(crate::ui::icons::ui_font_bold())
                    .size(15)
                    .color(theme::subtext()),
                Space::with_width(Length::Fill),
            ]
            .align_y(Alignment::Center),
            Space::with_height(16),
            tables,
        ].spacing(0).into()
    } else {
        achievements_tab_view(state)
    };

    let content = column![
        row![
            Space::with_width(Length::Fill),
            tab_selector,
            Space::with_width(Length::Fill),
            close_btn,
        ]
        .align_y(Alignment::Center),
        Space::with_height(20),
        main_body,
    ]
    .spacing(0);

    let outer = container(
        container(content)
            .padding(28)
            .max_width(1500)
            .max_height(950.0)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    color: theme::surface0(),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            })
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::with_alpha(theme::base(), 0.8))),
        ..Default::default()
    });

    mouse_area(outer)
        .interaction(iced::mouse::Interaction::Idle)
        .on_press(Message::Noop)
        .into()
}

fn get_artist_cover_data(artist: &str, tracks: &[crate::library::models::Track]) -> Option<Vec<u8>> {
    let mut artist_tracks: Vec<&crate::library::models::Track> = tracks.iter().filter(|t| t.artist == artist).collect();
    if !artist_tracks.is_empty() {
        use rand::seq::SliceRandom;
        let mut rng = rand::thread_rng();
        artist_tracks.shuffle(&mut rng);
        for t in artist_tracks {
            if let Some(data) = crate::library::scanner::load_cover(&t.path) {
                return Some(data);
            }
        }
    }
    None
}

fn get_album_cover_data(album: &str, tracks: &[crate::library::models::Track]) -> Option<Vec<u8>> {
    for t in tracks {
        if t.album == album {
            if let Some(data) = crate::library::scanner::load_cover(&t.path) {
                return Some(data);
            }
        }
    }
    None
}

fn get_genre_cover_data(genre: &str, tracks: &[crate::library::models::Track]) -> Option<Vec<u8>> {
    let mut album_tracks: HashMap<(String, String), Vec<&crate::library::models::Track>> = HashMap::new();
    for t in tracks {
        if !t.album.trim().is_empty() {
            album_tracks.entry((t.artist.clone(), t.album.clone())).or_default().push(t);
        }
    }

    let mut matching_albums = Vec::new();
    for ((_artist, _album_name), track_list) in album_tracks {
        let total = track_list.len();
        if total == 0 {
            continue;
        }
        let matching = track_list.iter().filter(|t| {
            if t.genre.contains("; ") {
                t.genre.split("; ").any(|g| g.trim() == genre)
            } else {
                t.genre.trim() == genre
            }
        }).count();
        let pct = (matching as f32) / (total as f32);
        if pct > 0.70 {
            matching_albums.push(track_list);
        }
    }

    if !matching_albums.is_empty() {
        use rand::seq::SliceRandom;
        let mut rng = rand::thread_rng();
        if let Some(selected_track_list) = matching_albums.choose(&mut rng) {
            for t in selected_track_list {
                if let Some(data) = crate::library::scanner::load_cover(&t.path) {
                    return Some(data);
                }
            }
        }
    }
    None
}

fn achievements_tab_view(state: &crate::app::AppState) -> Element<'_, Message> {
    let make_sub_tab = |label: &'static str, tab: crate::app::AchievementsSubTab| {
        let is_active = state.achievements_sub_tab == tab;
        button(
            text(label)
                .font(crate::ui::icons::ui_font_bold())
                .size(16)
        )
        .on_press(Message::SelectAchievementsSubTab(tab))
        .padding([6, 16])
        .style(move |_, status| {
            let is_hovered = status == iced::widget::button::Status::Hovered;
            iced::widget::button::Style {
                background: if is_active { Some(iced::Background::Color(theme::surface0())) } else { None },
                text_color: if is_active { theme::accent() } else if is_hovered { theme::text() } else { theme::subtext() },
                border: iced::Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            }
        })
    };

    let make_sort_btn = |label: &'static str, sort: crate::app::AchievementsSort| {
        let is_active = state.achievements_sort == sort;
        button(
            text(label)
                .font(crate::ui::icons::ui_font())
                .size(13)
        )
        .on_press(Message::SelectAchievementsSort(sort))
        .padding([4, 12])
        .style(move |_, status| {
            let is_hovered = status == iced::widget::button::Status::Hovered;
            iced::widget::button::Style {
                background: if is_active { Some(iced::Background::Color(theme::surface0())) } else { None },
                text_color: if is_active { theme::accent() } else if is_hovered { theme::text() } else { theme::subtext() },
                border: iced::Border { radius: 4.0.into(), ..Default::default() },
                ..Default::default()
            }
        })
    };

    let search_input = text_input(
        crate::locale::t("Search..."),
        &state.achievements_search_query,
    )
    .on_input(Message::AchievementsSearchChanged)
    .padding(6)
    .width(Length::Fixed(180.0));

    let top_bar = row![
        row![
            make_sub_tab(crate::locale::t("Artists"), crate::app::AchievementsSubTab::Artists),
            Space::with_width(8),
            make_sub_tab(crate::locale::t("Albums"), crate::app::AchievementsSubTab::Albums),
            Space::with_width(8),
            make_sub_tab(crate::locale::t("Genres"), crate::app::AchievementsSubTab::Genres),
        ].align_y(Alignment::Center),
        Space::with_width(Length::Fill),
        search_input,
        Space::with_width(Length::Fill),
        row![
            text(crate::locale::t("Sort:")).font(crate::ui::icons::ui_font()).size(13).color(theme::subtext()),
            Space::with_width(6),
            make_sort_btn(crate::locale::t("Level"), crate::app::AchievementsSort::AchievementLevel),
            Space::with_width(4),
            make_sort_btn(crate::locale::t("A-Z"), crate::app::AchievementsSort::Alphabetical),
        ].align_y(Alignment::Center),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .padding([0, 16]);

    // Filter the items by query (case-insensitive contains check)
    let query = state.achievements_search_query.to_lowercase();
    let filtered_items: Vec<&crate::app::AchievementItem> = state.achievements_items.iter()
        .filter(|item| item.name.to_lowercase().contains(&query))
        .collect();

    let total_items = filtered_items.len();
    let page_items = filtered_items.iter()
        .skip(state.achievements_offset)
        .take(5);

    // Auto-complete Suggestions (take up to 3 containing matching names)
    let mut suggestions = Vec::new();
    if !state.achievements_search_query.trim().is_empty() {
        let matches: Vec<String> = state.achievements_items.iter()
            .map(|item| item.name.clone())
            .filter(|name| name.to_lowercase().contains(&query) && name.to_lowercase() != query)
            .collect();
        suggestions = matches.into_iter().take(3).collect();
    }

    let suggestions_bar: Element<'_, Message> = if !suggestions.is_empty() {
        let mut sug_row = row![
            text(crate::locale::t("Suggestions:"))
                .font(crate::ui::icons::ui_font())
                .size(11)
                .color(theme::subtext()),
            Space::with_width(6)
        ].align_y(Alignment::Center);

        for sug in suggestions {
            let sug_clone = sug.clone();
            sug_row = sug_row.push(
                button(text(sug.clone()).font(crate::ui::icons::ui_font_for(&sug)).size(11))
                    .on_press(Message::AchievementsSearchChanged(sug_clone))
                    .padding([2, 8])
                    .style(move |_, status| {
                        let is_hovered = status == iced::widget::button::Status::Hovered;
                        iced::widget::button::Style {
                            background: Some(iced::Background::Color(theme::surface0())),
                            text_color: if is_hovered { theme::accent() } else { theme::text() },
                            border: iced::Border { radius: 4.0.into(), ..Default::default() },
                            ..Default::default()
                        }
                    })
            ).push(Space::with_width(6));
        }
        container(sug_row)
            .width(Length::Fill)
            .padding([0, 16])
            .into()
    } else {
        Space::with_height(0).into()
    };

    let mut list_col = column![].spacing(12).width(Length::Fill).padding(iced::Padding {
        top: 0.0,
        right: 12.0,
        bottom: 0.0,
        left: 0.0,
    });

    if filtered_items.is_empty() {
        list_col = list_col.push(
            container(text(crate::locale::t("No items found")).font(crate::ui::icons::ui_font()).color(theme::overlay0()))
                .padding(24)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
        );
    } else {
        for (_idx, item) in page_items.enumerate() {
            // Note: Since there are exactly 3 visible items per page, we render artwork for all of them.
            // Caching handles ensures 0% texture decoding overhead per frame.
            let cache_key = format!("{:?}:{}", state.achievements_sub_tab, item.name);

            let cached_cover = {
                let mut cache = state.achievements_cover_cache.lock().unwrap();
                if let Some(handle) = cache.get(&cache_key) {
                    handle.clone()
                } else {
                    let cover_data = match state.achievements_sub_tab {
                        crate::app::AchievementsSubTab::Artists => get_artist_cover_data(&item.name, &state.all_tracks),
                        crate::app::AchievementsSubTab::Albums => get_album_cover_data(&item.name, &state.all_tracks),
                        crate::app::AchievementsSubTab::Genres => get_genre_cover_data(&item.name, &state.all_tracks),
                    };
                    let handle = if let Some(data) = cover_data {
                        iced::widget::image::Handle::from_bytes(data)
                    } else {
                        let note_bytes = include_bytes!("../../../assets/OmaTUNES NOTE.png");
                        iced::widget::image::Handle::from_bytes(note_bytes.to_vec())
                    };
                    cache.insert(cache_key, handle.clone());
                    handle
                }
            };

            let cover_art: Element<Message> = image(cached_cover)
                .width(90)
                .height(90)
                .content_fit(iced::ContentFit::Cover)
                .into();

            let title_color = match item.highest_tier_score {
                1 => iced::Color::from_rgb(0.72, 0.45, 0.20), // Bronze
                2 => iced::Color::from_rgb(0.75, 0.75, 0.75), // Silver
                3 => iced::Color::from_rgb(0.83, 0.69, 0.22), // Gold
                4 => iced::Color::from_rgb(0.49, 0.78, 0.89), // Platinum Crown
                5 => iced::Color::from_rgb(0.62, 0.31, 0.87), // Legendary Gem
                _ => theme::text(),
            };

            let thresholds = match state.achievements_sub_tab {
                crate::app::AchievementsSubTab::Artists | crate::app::AchievementsSubTab::Albums => &crate::stats::ARTIST_THRESHOLDS,
                crate::app::AchievementsSubTab::Genres => &crate::stats::GENRE_THRESHOLDS,
            };

            let plays_f = item.plays as f32;
            let f: f32 = if plays_f < thresholds[0] as f32 {
                0.0 + 0.2 * (plays_f / thresholds[0] as f32)
            } else if plays_f < thresholds[1] as f32 {
                0.2 + 0.2 * ((plays_f - thresholds[0] as f32) / (thresholds[1] as f32 - thresholds[0] as f32))
            } else if plays_f < thresholds[2] as f32 {
                0.4 + 0.2 * ((plays_f - thresholds[1] as f32) / (thresholds[2] as f32 - thresholds[1] as f32))
            } else if plays_f < thresholds[3] as f32 {
                0.6 + 0.2 * ((plays_f - thresholds[2] as f32) / (thresholds[3] as f32 - thresholds[2] as f32))
            } else if plays_f < thresholds[4] as f32 {
                0.8 + 0.2 * ((plays_f - thresholds[3] as f32) / (thresholds[4] as f32 - thresholds[3] as f32))
            } else {
                1.0
            };

            let bar_inner: Element<Message> = if f <= 0.01 {
                Space::new(Length::Fill, Length::Fill).into()
            } else if f >= 0.99 {
                container(Space::new(Length::Fill, Length::Fill))
                    .width(Length::Fill)
                    .style(|_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(theme::accent())),
                        border: iced::Border { radius: 6.0.into(), ..Default::default() },
                        ..Default::default()
                    })
                    .into()
            } else {
                row![
                    container(Space::new(Length::Fill, Length::Fill))
                        .width(Length::FillPortion((f * 100.0) as u16))
                        .style(|_| iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::accent())),
                            border: iced::Border { radius: 6.0.into(), ..Default::default() },
                            ..Default::default()
                        }),
                    Space::new(Length::FillPortion(((1.0 - f) * 100.0) as u16), Length::Fill)
                ]
                .width(Length::Fill)
                .into()
            };

            let progress_line = container(
                container(bar_inner)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(|_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(theme::with_alpha(theme::accent(), 0.15))),
                        border: iced::Border { radius: 6.0.into(), ..Default::default() },
                        ..Default::default()
                    })
            )
            .width(Length::Fill)
            .height(58.0)
            .align_y(iced::alignment::Vertical::Center);

            let mut dots_row = row![].width(Length::Fill);
            for i in 0..5 {
                let thresh = thresholds[i];
                let achieved = item.plays >= thresh;
                let _tier_name = crate::stats::TIERS[i];
                
                let dot_char = match i {
                    0 | 1 | 2 => crate::ui::icons::ICON_TROPHY,
                    3 => crate::ui::icons::ICON_CROWN,
                    4 => crate::ui::icons::ICON_GEM,
                    _ => crate::ui::icons::ICON_TROPHY,
                };
                
                let tier_color = match i {
                    0 => iced::Color::from_rgb(0.72, 0.45, 0.20),
                    1 => iced::Color::from_rgb(0.75, 0.75, 0.75),
                    2 => iced::Color::from_rgb(0.83, 0.69, 0.22),
                    3 => iced::Color::from_rgb(0.49, 0.78, 0.89),
                    4 => iced::Color::from_rgb(0.62, 0.31, 0.87),
                    _ => theme::overlay0(),
                };

                let remaining = if achieved { 0 } else { thresh - item.plays };

                let tooltip_body: Element<'_, Message> = container(
                    column![
                        text(crate::locale::tf("{n} plays", &[("n", &thresh.to_string())]))
                            .font(crate::ui::icons::ui_font_bold())
                            .size(14)
                            .color(theme::text()),
                        text(if achieved {
                            crate::locale::t("Earned").to_string()
                        } else {
                            crate::locale::tf("{n} more plays to earn", &[("n", &remaining.to_string())])
                        })
                            .font(crate::ui::icons::ui_font())
                            .size(11)
                            .color(theme::subtext()),
                    ]
                    .spacing(2)
                )
                .padding(8)
                .style(|_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::surface0())),
                    border: iced::Border {
                        color: theme::overlay0(),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .into();

                let default_color = if achieved { tier_color } else { theme::text() };

                let icon_btn = button(
                    container(
                        text(dot_char)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .size(48),
                    )
                    .width(52)
                    .height(52)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                )
                .on_press(Message::Noop)
                .padding(0)
                .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                    let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                    iced::widget::button::Style {
                        background: None,
                        text_color: if is_hovered { tier_color } else { default_color },
                        border: iced::Border { radius: 6.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                });

                let icon_with_tooltip: Element<Message> = tooltip(
                    icon_btn,
                    tooltip_body,
                    iced::widget::tooltip::Position::Top,
                ).into();

                dots_row = dots_row.push(
                    container(icon_with_tooltip)
                        .width(Length::Fill)
                        .align_x(iced::alignment::Horizontal::Right)
                );
            }

            let milestone_bar = stack![
                progress_line,
                container(dots_row).width(Length::Fill).height(58.0).align_y(iced::alignment::Vertical::Center)
            ]
            .width(Length::Fill);

            let label_f = f.clamp(0.0, 1.0);
            let current_plays_bar: Element<Message> = if label_f <= 0.05 {
                row![
                    text(format!("{} plays", item.plays))
                        .font(crate::ui::icons::ui_font_bold())
                        .size(11)
                        .color(theme::accent()),
                    Space::with_width(Length::Fill)
                ].into()
            } else if label_f >= 0.95 {
                row![
                    Space::with_width(Length::Fill),
                    text(format!("{} plays", item.plays))
                        .font(crate::ui::icons::ui_font_bold())
                        .size(11)
                        .color(theme::accent())
                ].into()
            } else {
                row![
                    Space::new(Length::FillPortion((label_f * 100.0) as u16), Length::Shrink),
                    text(format!("{} plays", item.plays))
                        .font(crate::ui::icons::ui_font_bold())
                        .size(11)
                        .color(theme::accent()),
                    Space::new(Length::FillPortion(((1.0 - label_f) * 100.0) as u16), Length::Shrink)
                ]
                .width(Length::Fill)
                .into()
            };

            let right_col = column![
                text(item.name.clone())
                    .font(crate::ui::icons::ui_font_for_bold(&item.name))
                    .size(20)
                    .color(title_color)
                    .align_x(iced::alignment::Horizontal::Center)
                    .width(Length::Fill),
                Space::with_height(4),
                current_plays_bar,
                Space::with_height(2),
                milestone_bar,
            ]
            .spacing(0)
            .width(Length::Fill);

            let card_content = container(
                row![
                    cover_art,
                    Space::with_width(16),
                    right_col,
                    Space::with_width(8),
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill)
            )
            .padding([16, 16])
            .width(Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                border: iced::Border {
                    color: theme::surface0(),
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });

            let card_btn = button(card_content)
                .on_press(Message::Noop)
                .padding(0)
                .style(|_, status| {
                    let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                    iced::widget::button::Style {
                        background: None,
                        border: iced::Border {
                            color: if is_hovered { theme::accent() } else { iced::Color::TRANSPARENT },
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                });

            list_col = list_col.push(card_btn);
        }
    }

    let has_previous = state.achievements_offset >= 5;
    let has_next = state.achievements_offset + 5 < total_items;

    let prev_btn = if has_previous {
        button(text(crate::locale::t("Previous Page")).font(crate::ui::icons::ui_font_bold()).size(13))
            .on_press(Message::ShowPreviousAchievements)
            .padding([6, 12])
            .style(crate::ui::theme::secondary_button)
    } else {
        button(text(crate::locale::t("Previous Page")).font(crate::ui::icons::ui_font_bold()).size(13))
            .padding([6, 12])
            .style(|_, _| iced::widget::button::Style {
                text_color: theme::overlay0(),
                ..Default::default()
            })
    };

    let next_btn = if has_next {
        button(text(crate::locale::t("Next Page")).font(crate::ui::icons::ui_font_bold()).size(13))
            .on_press(Message::ShowMoreAchievements)
            .padding([6, 12])
            .style(crate::ui::theme::secondary_button)
    } else {
        button(text(crate::locale::t("Next Page")).font(crate::ui::icons::ui_font_bold()).size(13))
            .padding([6, 12])
            .style(|_, _| iced::widget::button::Style {
                text_color: theme::overlay0(),
                ..Default::default()
            })
    };

    let page_num = (state.achievements_offset / 5) + 1;
    let total_pages = ((total_items + 4) / 5).max(1);

    let pagination_bar = row![
        prev_btn,
        Space::with_width(16),
        text(crate::locale::tf("Page {page} of {total}", &[
            ("page", &page_num.to_string()),
            ("total", &total_pages.to_string()),
        ]))
            .font(crate::ui::icons::ui_font())
            .size(13)
            .color(theme::subtext()),
        Space::with_width(16),
        next_btn,
    ]
    .align_y(Alignment::Center);

    let bottom_bar = container(pagination_bar)
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .padding([8, 0]);

    column![
        top_bar,
        suggestions_bar,
        Space::with_height(8),
        list_col,
        Space::with_height(10),
        bottom_bar,
    ]
    .spacing(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}



pub fn song_breakdown_view(
    category: &str,
    name: &str,
    period_idx: usize,
    all_tracks: &[crate::library::models::Track],
) -> Element<'static, Message> {
    use iced::Color;

    let items = crate::stats::get_song_breakdown(category, name, period_idx, all_tracks);

    let text_size: u16 = 15;
    let small_size: u16 = 13;
    let total_items = items.len();

    fn format_song_mins(mins: f64) -> String {
        let h = (mins / 60.0).floor() as u64;
        let m = (mins.round() as u64) % 60;
        if h > 0 {
            format!("{}h {}m", h, m)
        } else {
            format!("{}m", m)
        }
    }

    let mut song_list = column![].spacing(3).width(Length::Fill);

    for (i, item) in items.into_iter().enumerate() {
        let rank = i + 1;
        let rank_color = if rank == 1 {
            Color::from_rgb(0.98, 0.80, 0.28)
        } else if rank == 2 {
            Color::from_rgb(0.70, 0.70, 0.70)
        } else if rank == 3 {
            Color::from_rgb(0.80, 0.52, 0.25)
        } else {
            theme::subtext()
        };
        let name_color: Color = if rank <= 3 { rank_color } else { theme::text() };

        let subtitle: String = match category {
            "Artist" => item.album.clone(),
            "Album" | "Genre" => item.artist.clone(),
            _ => item.artist.clone(),
        };

        let duration_mins = all_tracks.iter()
            .find(|t| t.path == item.track_path)
            .map(|t| t.duration.as_secs_f64() / 60.0)
            .unwrap_or(4.0);

        let total_mins = item.play_count as f64 * duration_mins;
        let stats_text = format!("{} plays \u{2022} {}", item.play_count, format_song_mins(total_mins));

        let row_item = row![
            text(format!("{:>2}", rank))
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(text_size)
                .color(rank_color),
            Space::with_width(6),
            text("\u{f001}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(text_size)
                .color(theme::text()),
            Space::with_width(6),
            column![
                text(item.title.clone())
                    .font(crate::ui::icons::ui_font_for(&item.title))
                    .size(text_size)
                    .color(name_color)
                    .width(Length::Fill),
                text(subtitle.clone())
                    .font(crate::ui::icons::ui_font_for(&subtitle))
                    .size(small_size)
                    .color(theme::subtext())
                    .width(Length::Fill),
            ]
            .spacing(0)
            .width(Length::Fill),
            text(stats_text)
                .font(crate::ui::icons::ui_font())
                .size(small_size)
                .color(theme::overlay0())
                .align_x(iced::alignment::Horizontal::Right),
            Space::with_width(16),
        ]
        .spacing(4)
        .align_y(Alignment::Start)
        .width(Length::Fill);
        song_list = song_list.push(row_item);

        if i < total_items - 1 {
            let sep: Element<'static, Message> = container(Space::with_height(0))
                .width(Length::Fill)
                .height(1)
                .style(|_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::surface0())),
                    ..Default::default()
                })
                .into();
            song_list = song_list.push(sep);
        }
    }

    let close_btn = |msg: Message| {
        button(
            text("\u{f00d}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(18)
        )
        .on_press(msg)
        .padding(6)
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                background: if is_hovered { Some(iced::Background::Color(theme::surface0())) } else { None },
                text_color: if is_hovered { theme::accent() } else { theme::text() },
                border: iced::Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
    };

    let back_btn = |msg: Message| {
        button(
            text("\u{f060}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(18)
                .color(theme::accent()),
        )
        .on_press(msg)
        .padding(6)
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                background: if is_hovered { Some(iced::Background::Color(theme::surface0())) } else { None },
                text_color: if is_hovered { theme::accent() } else { theme::text() },
                border: iced::Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
    };

    let content = column![
        row![
            back_btn(Message::CloseBreakdownSongView),
            Space::with_width(12),
            text(crate::locale::tf("{name} — Song Breakdown", &[("name", name)]))
                .font(crate::ui::icons::ui_font_for_bold(name))
                .size(20)
                .color(theme::accent()),
            Space::with_width(Length::Fill),
            close_btn(Message::ClosePeriodBreakdown),
        ]
        .align_y(Alignment::Center),
        Space::with_height(16),
        text(crate::locale::tf("Top {n} songs by play count", &[("n", &total_items.min(100).to_string())]))
            .font(crate::ui::icons::ui_font())
            .size(14)
            .color(theme::subtext()),
        Space::with_height(12),
        scrollable(song_list).height(Length::Fill),
    ];

    let inner = container(content)
        .padding(28)
        .max_width(1500)
        .max_height(585)
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::mantle())),
            border: iced::Border {
                color: theme::surface0(),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        });

    let outer = container(inner)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::with_alpha(theme::base(), 0.8))),
            ..Default::default()
        });

    mouse_area(outer)
        .interaction(iced::mouse::Interaction::Idle)
        .on_press(Message::Noop)
        .into()
}
