use std::collections::HashMap;
use iced::widget::{column, container, image, row, text, Space, button, slider, mouse_area, stack, scrollable, tooltip, text_input};
use iced::{Alignment, Element, Length};

use crate::app::{AppState, Message, MIN_VOLUME_SLIDER_WIDTH, MAX_VOLUME_SLIDER_WIDTH, PLAYER_FIXED_WIDTH};
use crate::audio::PlaybackState;
use crate::ui::components::progress;
use crate::ui::{icons, theme};

/// Half-second offset so lyrics don't appear ahead of the audio
pub const LYRICS_OFFSET: std::time::Duration = std::time::Duration::from_millis(500);

pub fn view(state: &AppState) -> Element<'_, Message> {
    let is_allowed = state.window_width >= (crate::app::MIN_NON_DRAWER_WIDTH + 450.0);
    let tab_strip_height = state.player_height - 28.0;
    let btn_slot_height = if is_allowed { tab_strip_height / 3.0 } else { 0.0 };
    // button = icon(28) + padding([4,8]) vertical = 28 + 8 = 36px
    let btn_content_height = 28.0 + 8.0; // icon_size + vertical_padding
    let _centering_space = if is_allowed { (btn_slot_height - btn_content_height) / 2.0 } else { 0.0 };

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
                .shaping(icons::shaping_for(&title_text))
        )
        .on_press(Message::FocusSongName)
        .style(iced::widget::button::text)
        .padding(0);

        let artist_btn = button(
            text(&track.artist)
                .color(theme::subtext())
                .size(16)
                .font(icons::ui_font_for(&track.artist))
                .shaping(icons::shaping_for(&track.artist))
        )
        .on_press(Message::FocusArtistName)
        .style(iced::widget::button::text)
        .padding(0);

        let artist_badge: Element<'_, Message> = if state.show_achievements_in_ui() {
            if let Some(a) = crate::stats::get_highest_achievement("Artist", &track.artist) {
                row![
                    Space::with_width(6),
                    image(icons::award_handle("All-Time", &a.tier))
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
                .shaping(icons::shaping_for(&album_label))
        )
        .on_press(Message::FocusAlbumName)
        .style(iced::widget::button::text)
        .padding(0);

        let album_badge: Element<'_, Message> = if state.show_achievements_in_ui() {
            if let Some(a) = crate::stats::get_highest_achievement("Album", &track.album) {
                row![
                    Space::with_width(6),
                    image(icons::award_handle("All-Time", &a.tier))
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
            text(state.strings.no_track).color(theme::overlay0()).size(16),
        ]
        .into()
    };

    // Cover art scales with player height resize split
    let cover_size = state.player_height - 32.0;

    // Album cover (Click opens the enlarged cover viewer; hover shows adaptive-contrast
    // maximize icon top-right and direct Mini Player button bottom-right)
    let display_cover = state.get_display_cover();
    let has_cover = display_cover.is_some();
    let (top_right_light, bottom_right_light) = state.cover_corner_is_light();

    let cover_art: Element<Message> = if let Some(handle) = display_cover {
        image(handle)
            .width(cover_size as u16)
            .height(cover_size as u16)
            .content_fit(iced::ContentFit::Cover)
            .into()
    } else {
        let handle = icons::placeholder_handle();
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

    let cover_with_expand: Element<Message> = if has_cover && state.is_hovering_player_cover {
        let expand_color = if top_right_light {
            iced::Color::from_rgba(0.11, 0.13, 0.18, 0.86)
        } else {
            iced::Color::from_rgba(0.95, 0.96, 0.98, 0.92)
        };
        let expand_indicator = container(
            text(icons::ICON_EXPAND)
                .font(icons::NERD_FONT_MONO)
                .size(19)
                .color(expand_color),
        )
        .width(cover_size)
        .height(cover_size)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top)
        .padding(8);

        iced::widget::stack![cover_art, expand_indicator].into()
    } else {
        cover_art
    };

    let base_cover_btn = button(cover_with_expand)
        .on_press(Message::OpenCoverViewer)
        .style(iced::widget::button::text)
        .padding(0);

    let cover_layered: Element<Message> = if has_cover && state.is_hovering_player_cover {
        let mini_btn = iced::widget::tooltip(
            button(
                image(icons::mini_player_icon_handle(bottom_right_light))
                    .width(24)
                    .height(24)
                    .content_fit(iced::ContentFit::Contain),
            )
            .on_press(Message::OpenMiniPlayer)
            .padding(2)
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
            iced::widget::tooltip::Position::Right,
        );

        let bottom_right_mini = container(mini_btn)
            .width(cover_size)
            .height(cover_size)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(7);

        iced::widget::stack![base_cover_btn, bottom_right_mini].into()
    } else {
        base_cover_btn.into()
    };

    let cover = iced::widget::mouse_area(cover_layered)
        .on_enter(Message::HoverPlayerCover(true))
        .on_exit(Message::HoverPlayerCover(false));

    let is_allowed = state.window_width >= (crate::app::MIN_NON_DRAWER_WIDTH + 450.0);
    let player_width = if state.right_panel_tab.is_some() && is_allowed {
        state.window_width - 62.0 - state.right_panel_width
    } else if is_allowed {
        state.window_width - 56.0
    } else {
        state.window_width
    };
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

    let left_side_width = if state.right_panel_tab.is_some() {
        Length::Fill
    } else {
        Length::Fill
    };

    let player_container = container(player_row)
        .style(theme::player_panel)
        .width(left_side_width)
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

pub fn tab_strip(state: &AppState) -> Element<'_, Message> {
    let tab_btn = |tab: crate::app::RightPanelTab, icon_str: &'static str, tooltip_text: &'static str| {
        let is_active = state.right_panel_tab == Some(tab);
        let btn_icon = text(icon_str)
            .size(28)
            .font(crate::ui::icons::NERD_FONT_MONO);

        let btn = button(container(btn_icon).center_x(Length::Fill).center_y(Length::Fill))
            .on_press(Message::ToggleRightPanelTab(tab))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                iced::widget::button::Style {
                    background: Some(iced::Background::Color(if is_active {
                        theme::surface0()
                    } else if is_hovered {
                        theme::surface0()
                    } else {
                        iced::Color::TRANSPARENT
                    })),
                    text_color: if is_active {
                        theme::accent()
                    } else if is_hovered {
                        theme::text()
                    } else {
                        theme::subtext()
                    },
                    ..Default::default()
                }
            })
            .padding(0);

        let tooltip_content = container(
            text(tooltip_text)
                .size(13)
                .font(crate::ui::icons::ui_font())
                .color(theme::text())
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
        });

        container(tooltip(btn, tooltip_content, iced::widget::tooltip::Position::Left))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: None,
                ..Default::default()
            })
    };

    container(
        column![
            tab_btn(crate::app::RightPanelTab::Visualizer, crate::ui::icons::ICON_VISUALIZER, "Visualizer"),
            tab_btn(crate::app::RightPanelTab::Lyrics, crate::ui::icons::ICON_LYRICS, "Lyrics"),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .spacing(0)
    )
    .width(56.0)
    .height(Length::Fill)
    .style(|_| iced::widget::container::Style {
        background: None,
        border: iced::Border {
            color: theme::surface0(),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    })
    .into()
}

pub fn right_panel(state: &AppState) -> Option<Element<'_, Message>> {
    let is_allowed = state.window_width >= (crate::app::MIN_NON_DRAWER_WIDTH + 450.0);
    if !is_allowed {
        return None;
    }
    let tab = state.right_panel_tab?;
    let pane_content: Element<'_, Message> = match tab {
        crate::app::RightPanelTab::Visualizer => {
            let mode_names = [
                "Mirrored Spectrograph",
                "Radial Pulse",
                "Liquid Ribbon",
                "Particle Constellation",
                "Depth Tunnel",
                "Rolling Plains",
                "Kaleidoscope Mirror",
                "Cosmic Aurora",
                "Synthwave Horizon",
            ];

            let mut dots_row = row![].spacing(6).align_y(Alignment::Center);

            // Random Visualizer Selector Button (Shuffle / Random icon)
            let dice_btn = button(
                text(crate::ui::icons::ICON_SHUFFLE)
                    .font(crate::ui::icons::NERD_FONT)
                    .size(13)
            )
            .on_press(crate::app::Message::SelectRandomVisualizerMode)
            .padding(2)
            .style(|_, status| {
                let color = match status {
                    iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => theme::text(),
                    _ => theme::subtext(),
                };
                iced::widget::button::Style {
                    text_color: color,
                    background: Some(iced::Background::Color(iced::Color::TRANSPARENT)),
                    border: iced::Border { radius: 4.0.into(), ..Default::default() },
                    ..Default::default()
                }
            });

            let dice_tooltip = tooltip(
                dice_btn,
                text("Random Visualizer Mode").size(12),
                tooltip::Position::Top,
            );

            dots_row = dots_row.push(dice_tooltip).push(Space::with_width(4));

            for idx in 0..9 {
                let is_selected = state.visualizer_mode == idx;
                let icon_glyph = if is_selected { "\u{f192}" } else { "\u{f10c}" }; // nf-fa-dot_circle_o / nf-fa-circle_o

                let dot_btn = button(
                    text(icon_glyph)
                        .font(crate::ui::icons::NERD_FONT)
                        .size(12)
                )
                .on_press(crate::app::Message::SelectVisualizerMode(idx))
                .padding(2)
                .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                    let icon_color = match status {
                        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                            if is_selected {
                                theme::accent()
                            } else {
                                theme::text()
                            }
                        }
                        _ => {
                            if is_selected {
                                theme::accent()
                            } else {
                                theme::subtext()
                            }
                        }
                    };

                    iced::widget::button::Style {
                        text_color: icon_color,
                        background: Some(iced::Background::Color(iced::Color::TRANSPARENT)),
                        border: iced::Border { radius: 2.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                });

                let dot_tooltip = tooltip(
                    dot_btn,
                    text(mode_names[idx]).size(12),
                    tooltip::Position::Top,
                );

                dots_row = dots_row.push(dot_tooltip);
            }

            let spectrum_canvas = crate::ui::views::spectrum::view(
                &state.spectrum_bands,
                &state.spectrum_history,
                state.visualizer_mode,
                state.animation_tick,
                state.visualizer_sensitivity,
                state.ghost_decay,
                state.color_shift_speed,
                state.spectrograph_bar_count,
                state.visualizer_bg_mode,
                &state.visualizer_bg_color,
                state.aurora_preset,
                state.depth_warp_speed,
                state.kaleidoscope_axes,
            );

            let overlay_stack = stack![
                container(spectrum_canvas)
                    .width(Length::Fill)
                    .height(Length::Fill),
                container(dots_row)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Bottom)
                    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 8.0, left: 0.0 }),
            ]
            .width(Length::Fill)
            .height(Length::Fill);

            container(overlay_stack)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
        crate::app::RightPanelTab::Statistics => {
            container(Space::new(Length::Fill, Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
        crate::app::RightPanelTab::Lyrics => {
            let display_track = if !matches!(state.playback_state, crate::audio::PlaybackState::Stopped) {
                state.current_track.as_ref()
            } else {
                state.selected_track.as_ref()
            };

            if let Some(track) = display_track {
                if track.lyrics.trim().is_empty() {
                    container(
                        text("No lyrics available.")
                            .color(theme::overlay0())
                            .size(14)
                            .align_y(iced::alignment::Vertical::Center)
                            .align_x(iced::alignment::Horizontal::Center)
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .into()
                } else {
                    let lrc_lines = parse_lrc(&track.lyrics);
                    if !lrc_lines.is_empty() {
                        // Apply half-second delay: use position minus offset
                        let adjusted_pos = state.position.saturating_sub(LYRICS_OFFSET);

                        let active_idx = lrc_lines.iter().position(|l| l.time > adjusted_pos)
                            .map(|idx| if idx > 0 { idx - 1 } else { 0 })
                            .unwrap_or_else(|| lrc_lines.len() - 1);

                         // Show ALL lines in a scrollable container; highlight the active one
                         let mut lines_col = column![].spacing(6).align_x(Alignment::Center).width(Length::Fill);
                         lines_col = lines_col.push(iced::widget::Space::with_height(108.0));

                         let available_width = (state.right_panel_width - 40.0).max(100.0);

                         for i in 0..lrc_lines.len() {
                             let line = &lrc_lines[i];
                             let is_active = i == active_idx;
                             let is_interim = (active_idx > 0 && i == active_idx - 1) || (i == active_idx + 1);
                             let line_time = line.time;

                             let font_size = if is_active { 20 } else { 17 };
                             let char_width = 0.60 * font_size as f32;
                             let max_chars = ((available_width / char_width).floor() as usize).max(10);
                             let sub_lines = wrap_text(&line.text, max_chars);

                             let mut text_col = column![].spacing(2).align_x(Alignment::Center).width(Length::Fill);
                             for sub_line in sub_lines {
                                 let txt = text(sub_line.clone())
                                     .size(font_size)
                                     .font(if is_active {
                                         icons::ui_font_for_bold(&sub_line)
                                     } else {
                                         icons::ui_font_for(&sub_line)
                                     })
                                     .shaping(icons::shaping_for(&sub_line))
                                     .width(Length::Fill)
                                     .align_x(iced::alignment::Horizontal::Center);
                                 text_col = text_col.push(txt);
                             }

                             let container_element = container(text_col)
                                 .width(Length::Fill)
                                 .align_x(iced::alignment::Horizontal::Center);

                             // Each line is clickable to seek to that timestamp
                             let line_btn = button(container_element)
                                 .on_press(Message::SeekToLyric(line_time))
                                 .width(Length::Fill)
                                 .padding([4, 8])
                                 .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                                     let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                                     iced::widget::button::Style {
                                         background: if is_hovered {
                                             Some(iced::Background::Color(theme::with_alpha(theme::accent(), 0.1)))
                                         } else {
                                             None
                                         },
                                         text_color: if is_active {
                                             theme::accent()
                                         } else if is_hovered {
                                             theme::text()
                                         } else if is_interim {
                                             theme::lerp_color(theme::accent(), theme::overlay0(), 0.5)
                                         } else {
                                             theme::overlay0()
                                         },
                                         border: iced::Border {
                                             radius: 4.0.into(),
                                             ..Default::default()
                                         },
                                         ..Default::default()
                                     }
                                 });

                             lines_col = lines_col.push(line_btn);
                         }
                         lines_col = lines_col.push(iced::widget::Space::with_height(108.0));

                        scrollable(
                            container(lines_col)
                                .width(Length::Fill)
                                .padding([16, 12])
                                .center_x(Length::Fill)
                        )
                        .id(state.lyrics_scroll_id.clone())
                        .height(Length::Fill)
                        .into()
                    } else {
                        // Unsynchronized lyrics: plain scrollable text
                        scrollable(
                            container(
                                text(track.lyrics.clone())
                                    .color(theme::text())
                                    .size(17)
                                    .font(icons::ui_font_for(&track.lyrics))
                                    .shaping(icons::shaping_for(&track.lyrics))
                            )
                            .width(Length::Fill)
                            .padding(12)
                            .center_x(Length::Fill)
                        )
                        .height(Length::Fill)
                        .into()
                    }
                }
            } else {
                container(
                    text("No track selected")
                        .color(theme::overlay0())
                        .size(16)
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into()
            }
        }
    };

    let close_btn = button(
        text("\u{f00d}")
            .font(crate::ui::icons::NERD_FONT_MONO)
            .size(14)
    )
    .on_press(Message::ToggleRightPanelTab(tab))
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

    let close_container = container(close_btn)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top)
        .padding([8, 8]);

    let pane_stack = stack![
        pane_content,
        close_container,
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    let pane = container(pane_stack)
        .style(theme::player_panel)
        .width(Length::Fixed(state.right_panel_width))
        .height(Length::Fixed(state.player_height));

    let panel_drag_handle = mouse_area(
        container(Space::new(Length::Fixed(1.0), Length::Fill))
            .width(Length::Fixed(1.0))
            .height(Length::Fill)
            .style(move |_| iced::widget::container::Style {
                background: Some(iced::Background::Color(
                    if state.dragging_right_panel || state.is_hovering_right_panel_resizer {
                        theme::accent()
                    } else {
                        theme::surface0()
                    }
                )),
                ..Default::default()
            })
    )
    .on_press(Message::RightPanelDragStart)
    .on_enter(Message::HoverRightPanelResizer(true))
    .on_exit(Message::HoverRightPanelResizer(false))
    .interaction(iced::mouse::Interaction::ResizingHorizontally);

    Some(
        row![
            panel_drag_handle,
            pane
        ]
        .height(Length::Fixed(state.player_height))
        .into()
    )
}

pub struct LrcLine {
    pub time: std::time::Duration,
    pub text: String,
}

pub fn parse_lrc(lyrics: &str) -> Vec<LrcLine> {
    let mut lines = Vec::new();
    for line in lyrics.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            if let Some(end_bracket) = line.find(']') {
                let time_str = &line[1..end_bracket];
                let text_str = &line[end_bracket + 1..];
                if let Some((min_str, sec_str)) = time_str.split_once(':') {
                    if let Ok(min) = min_str.parse::<u64>() {
                        if let Ok(sec) = sec_str.parse::<f32>() {
                            let total_secs = min * 60 + sec.floor() as u64;
                            let ms = ((sec - sec.floor()) * 1000.0) as u32;
                            let time = std::time::Duration::new(total_secs, ms * 1_000_000);
                            lines.push(LrcLine {
                                time,
                                text: text_str.trim().to_string(),
                            });
                        }
                    }
                }
            }
        }
    }
    lines.sort_by_key(|l| l.time);
    lines
}

fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut sub_lines = Vec::new();
    let text_trimmed = text.trim();
    if text_trimmed.is_empty() {
        return vec![String::new()];
    }

    for paragraph in text_trimmed.lines() {
        let mut current_line = String::new();
        for word in paragraph.split_whitespace() {
            if current_line.is_empty() {
                current_line.push_str(word);
            } else if current_line.len() + 1 + word.len() <= max_chars {
                current_line.push(' ');
                current_line.push_str(word);
            } else {
                sub_lines.push(current_line);
                current_line = String::from(word);
            }
        }
        if !current_line.is_empty() {
            sub_lines.push(current_line);
        }
    }

    if sub_lines.is_empty() {
        sub_lines.push(String::new());
    }
    sub_lines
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
            let hour_label = if h == 1 { "hour" } else { "hours" };
            format!("{h} {hour_label} {m} Mins")
        } else {
            format!("{m} Mins")
        }
    };

    let period_tabs_data = [
        (crate::ui::icons::ICON_CALENDAR_DAY, "Day"),
        (crate::ui::icons::ICON_CALENDAR_WEEK, "Week"),
        (crate::ui::icons::ICON_CALENDAR_MONTH_FA, "Month"),
        (crate::ui::icons::ICON_CALENDAR_YEAR, "Year"),
        (crate::ui::icons::ICON_ALL_TIME, "All-Time"),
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
                text("No data yet")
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
                            .shaping(crate::ui::icons::shaping_for(&display_name))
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
        build_col("Artist", '\u{f4ff}', &breakdown.artist_minutes, &format_hours, text_size, small_size, |name| Message::SelectArtistFromBreakdown(name), is_all_time, artist_changes.as_ref(), viewed_changes.as_ref()),
        Space::with_width(12),
        sep(),
        Space::with_width(12),
        build_col("Album", '\u{e271}', &breakdown.album_minutes, &format_hours, text_size, small_size, |name| Message::SelectAlbumFromBreakdown(name), is_all_time, album_changes.as_ref(), viewed_changes.as_ref()),
        Space::with_width(12),
        sep(),
        Space::with_width(12),
        build_col("Genre", '\u{f02b}', &breakdown.genre_minutes, &format_hours, text_size, small_size, |name| Message::SelectGenreFromBreakdown(name), is_all_time, genre_changes.as_ref(), viewed_changes.as_ref()),
        Space::with_width(12),
    ]
    .spacing(0)
    .width(Length::Fill);

    let mut tab_selector = row![
        button(
            text("Leaderboards")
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
            text("Achievements")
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

    if let Some(&latest_year) = state.wrapped_available_years.first() {
        tab_selector = tab_selector
            .push(Space::with_width(12))
            .push(
                button(
                    row![
                        text(crate::ui::icons::ICON_CROWN)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .size(16)
                            .color(theme::accent()),
                        Space::with_width(6),
                        text(format!("{latest_year} Wrapped"))
                            .font(crate::ui::icons::ui_font_bold())
                            .size(17)
                            .color(theme::accent()),
                    ]
                    .align_y(Alignment::Center),
                )
                .on_press(Message::OpenWrapped(latest_year))
                .padding([4, 12])
                .style(|_, status| {
                    let is_hovered = status == iced::widget::button::Status::Hovered;
                    iced::widget::button::Style {
                        background: Some(iced::Background::Color(if is_hovered {
                            theme::with_alpha(theme::accent(), 0.22)
                        } else {
                            theme::with_alpha(theme::accent(), 0.12)
                        })),
                        text_color: theme::accent(),
                        border: iced::Border {
                            color: theme::with_alpha(theme::accent(), 0.5),
                            width: 1.0,
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
    }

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
                text(&breakdown.period_label)
                    .font(crate::ui::icons::ui_font_bold())
                    .size(15)
                    .color(theme::accent()),
                text(" - ")
                    .font(crate::ui::icons::ui_font_bold())
                    .size(15)
                    .color(theme::subtext()),
                text(format!("{} Tracks | {} played", breakdown.total_plays, format_header_time(breakdown.total_minutes)))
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
        "Search...",
        &state.achievements_search_query,
    )
    .on_input(Message::AchievementsSearchChanged)
    .padding(6)
    .width(Length::Fixed(180.0));

    let top_bar = row![
        row![
            make_sub_tab("Artists", crate::app::AchievementsSubTab::Artists),
            Space::with_width(8),
            make_sub_tab("Albums", crate::app::AchievementsSubTab::Albums),
            Space::with_width(8),
            make_sub_tab("Genres", crate::app::AchievementsSubTab::Genres),
        ].align_y(Alignment::Center),
        Space::with_width(Length::Fill),
        search_input,
        Space::with_width(Length::Fill),
        row![
            text("Sort:").font(crate::ui::icons::ui_font()).size(13).color(theme::subtext()),
            Space::with_width(6),
            make_sort_btn("Level", crate::app::AchievementsSort::AchievementLevel),
            Space::with_width(4),
            make_sort_btn("A-Z", crate::app::AchievementsSort::Alphabetical),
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
            text("Suggestions:")
                .font(crate::ui::icons::ui_font())
                .size(11)
                .color(theme::subtext()),
            Space::with_width(6)
        ].align_y(Alignment::Center);

        for sug in suggestions {
            let sug_clone = sug.clone();
            sug_row = sug_row.push(
                button(text(sug.clone()).font(crate::ui::icons::ui_font_for(&sug)).shaping(crate::ui::icons::shaping_for(&sug)).size(11))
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
            container(text("No items found").font(crate::ui::icons::ui_font()).color(theme::overlay0()))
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
                        icons::placeholder_handle()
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
                        text(format!("{} plays", thresh))
                            .font(crate::ui::icons::ui_font_bold())
                            .size(14)
                            .color(theme::text()),
                        text(if achieved {
                            "Earned".to_string()
                        } else {
                            format!("{} more plays to earn", remaining)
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
                    .shaping(crate::ui::icons::shaping_for(&item.name))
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
        button(text("Previous Page").font(crate::ui::icons::ui_font_bold()).size(13))
            .on_press(Message::ShowPreviousAchievements)
            .padding([6, 12])
            .style(crate::ui::theme::secondary_button)
    } else {
        button(text("Previous Page").font(crate::ui::icons::ui_font_bold()).size(13))
            .padding([6, 12])
            .style(|_, _| iced::widget::button::Style {
                text_color: theme::overlay0(),
                ..Default::default()
            })
    };

    let next_btn = if has_next {
        button(text("Next Page").font(crate::ui::icons::ui_font_bold()).size(13))
            .on_press(Message::ShowMoreAchievements)
            .padding([6, 12])
            .style(crate::ui::theme::secondary_button)
    } else {
        button(text("Next Page").font(crate::ui::icons::ui_font_bold()).size(13))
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
        text(format!("Page {} of {}", page_num, total_pages))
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
                    .shaping(crate::ui::icons::shaping_for(&item.title))
                    .size(text_size)
                    .color(name_color)
                    .width(Length::Fill),
                text(subtitle.clone())
                    .font(crate::ui::icons::ui_font_for(&subtitle))
                    .shaping(crate::ui::icons::shaping_for(&subtitle))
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
            text(format!("{} \u{2014} Song Breakdown", name))
                .font(crate::ui::icons::ui_font_for_bold(name))
                .shaping(crate::ui::icons::shaping_for(name))
                .size(20)
                .color(theme::accent()),
            Space::with_width(Length::Fill),
            close_btn(Message::ClosePeriodBreakdown),
        ]
        .align_y(Alignment::Center),
        Space::with_height(16),
        text(format!("Top {} songs by play count", total_items.min(100)))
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
