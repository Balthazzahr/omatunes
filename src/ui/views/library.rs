use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use iced::widget::{button, column, container, mouse_area, row, scrollable, text, Space, checkbox, text_input, stack, tooltip};
use iced::{Alignment, Element, Length};

use crate::app::{AppState, Message, ViewMode, SortColumn, PlaylistDialogMode};
use crate::ui::theme;

pub fn view(state: &AppState) -> Element<'_, Message> {
    let sidebar = folder_sidebar(state);
    let main_content: Element<'_, Message> = if let Some(ref builder_state) = state.smart_playlist_builder {
        let mut unique_artists: Vec<String> = state.all_tracks.iter().map(|t| t.artist.clone()).collect();
        unique_artists.sort();
        unique_artists.dedup();

        let mut unique_albums: Vec<String> = state.all_tracks.iter().map(|t| t.album.clone()).collect();
        unique_albums.sort();
        unique_albums.dedup();

        let mut unique_genres: Vec<String> = state.all_tracks.iter()
            .flat_map(|t| {
                if t.genre.contains("; ") {
                    t.genre.split("; ").map(|g| g.trim().to_string()).collect::<Vec<_>>()
                } else {
                    vec![t.genre.clone()]
                }
            })
            .filter(|s| !s.trim().is_empty())
            .collect();
        unique_genres.sort();
        unique_genres.dedup();

        crate::ui::components::smart_playlist_builder::view(
            builder_state,
            &unique_artists,
            &unique_albums,
            &unique_genres,
        )
    } else {
        track_list_view(state)
    };

    let drag_handle = mouse_area(
        container(Space::new(Length::Fixed(1.0), Length::Fill))
            .width(Length::Fixed(1.0))
            .height(Length::Fill)
            .style(move |_| iced::widget::container::Style {
                background: Some(iced::Background::Color(if state.dragging_sidebar || state.is_hovering_sidebar_resizer { theme::accent() } else { theme::surface0() })),
                ..Default::default()
            })
    )
    .on_press(Message::SidebarDragStart)
    .on_enter(Message::HoverSidebarResizer(true))
    .on_exit(Message::HoverSidebarResizer(false))
    .interaction(iced::mouse::Interaction::ResizingHorizontally);

    row![sidebar, drag_handle, main_content]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn folder_sidebar(state: &AppState) -> Element<'_, Message> {
    let total_width = state.sidebar_width.round() - 16.0;
    let available_width = total_width - 12.0;
    let tab_width_1 = (available_width / 3.0).floor();
    let tab_width_2 = (available_width / 3.0).floor();
    let tab_width_3 = available_width - tab_width_1 - tab_width_2;

    let tab_btn = |mode: ViewMode, icon: &'static str, label: &'static str, width: f32| {
        let is_active = state.view_mode == mode && state.selected_playlist.is_none();
        let btn_icon = text(icon)
            .size(21)
            .font(crate::ui::icons::NERD_FONT_MONO);
        
        let btn = button(container(btn_icon).center_x(Length::Fill).center_y(Length::Fill))
            .on_press(Message::SelectViewMode(mode))
            .width(width)
            .height(27.0)
            .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                iced::widget::button::Style {
                    background: if is_hovered {
                        Some(iced::Background::Color(theme::with_alpha(theme::surface0(), 0.5)))
                    } else {
                        None
                    },
                    border: iced::Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    text_color: if is_active {
                        theme::accent()
                    } else if is_hovered {
                        theme::text()
                    } else {
                        theme::subtext()
                    },
                    shadow: iced::Shadow::default(),
                }
            })
            .padding(0);

        let tooltip_content = container(
            text(label)
                .size(11)
                .font(crate::ui::icons::ui_font())
                .color(theme::text())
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
        });

        tooltip(btn, tooltip_content, tooltip::Position::Top)
    };

    let filter_tabs = row![
        tab_btn(ViewMode::Artists, crate::ui::icons::ICON_PERSON, "Artists", tab_width_1),
        tab_btn(ViewMode::Albums, crate::ui::icons::ICON_CD, "Albums", tab_width_2),
        tab_btn(ViewMode::Genres, crate::ui::icons::ICON_TAG, "Genres", tab_width_3),
    ]
    .spacing(6.0)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let sidebar_search_placeholder = match state.view_mode {
        ViewMode::Artists | ViewMode::NowPlaying => "Search Artists...",
        ViewMode::Albums => "Search Albums...",
        ViewMode::Genres => "Search Genres...",
    };

    let sidebar_search_clear_btn: Element<'_, Message> = if !state.sidebar_search.is_empty() {
        button(
            text("\u{f00d}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(13)
                .color(theme::red())
        )
        .on_press(Message::SidebarSearchChanged(String::new()))
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                background: Some(iced::Background::Color(iced::Color::TRANSPARENT)),
                text_color: if is_hovered {
                    theme::text()
                } else {
                    theme::red()
                },
                border: iced::Border::default(),
                shadow: iced::Shadow::default(),
            }
        })
        .padding([2, 4])
        .into()
    } else {
        Space::with_width(0.0).into()
    };

    let sidebar_search_input_field = text_input(sidebar_search_placeholder, &state.sidebar_search)
        .id(iced::widget::text_input::Id::new("sidebar_search_input"))
        .on_input(Message::SidebarSearchChanged)
        .padding([4, 6])
        .size(13)
        .width(Length::Fill);

    let permanent_sidebar_search_bar: Element<'_, Message> = container(
        row![
            text("\u{f002}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(14)
                .color(theme::subtext()),
            Space::with_width(6),
            sidebar_search_input_field,
            sidebar_search_clear_btn,
        ]
        .align_y(Alignment::Center)
        .padding([2, 8])
        .width(Length::Fill)
    )
    .width(Length::Fill)
    .height(34.0)
    .align_y(iced::alignment::Vertical::Center)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::mantle())),
        border: iced::Border {
            color: theme::surface0(),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    })
    .into();

    let sidebar_items: Element<Message> = match state.view_mode {
        ViewMode::Artists | ViewMode::NowPlaying => {
            let mut list_items: Vec<Element<'_, Message>> = state.artists().into_iter().map(|artist| {
                let is_selected = state.selected_artist.as_ref() == Some(&artist) && state.selected_playlist.is_none();

                let label_color = if is_selected { theme::accent() } else { theme::text() };
                
                let badge_el: Element<'_, Message> = if state.show_achievements_in_ui() {
                    if let Some(a) = crate::stats::get_highest_achievement("Artist", &artist) {
                        row![
                            Space::with_width(6),
                            iced::widget::image(crate::ui::icons::award_handle("All-Time", &a.tier))
                                .width(iced::Length::Fixed(12.0))
                                .height(iced::Length::Fixed(12.0)),
                        ].into()
                    } else {
                        Space::with_width(0).into()
                    }
                } else {
                    Space::with_width(0).into()
                };

                let mut label_row = row![
                    text(crate::ui::icons::ICON_PERSON)
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .size(13)
                        .color(label_color),
                    Space::with_width(6),
                    text(artist.clone())
                        .color(label_color)
                        .size(13)
                        .font(crate::ui::icons::ui_font_for(&artist))
                        .shaping(crate::ui::icons::shaping_for(&artist)),
                ].align_y(Alignment::Center);

                label_row = label_row.push(badge_el);
                let label: Element<Message> = label_row.into();

                let context_btn = button(
                    text("\u{f142}")
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .color(theme::overlay0())
                        .size(13)
                )
                .on_press(Message::ToggleContextMenu(Some(crate::app::ContextMenuTarget::Artist(artist.clone()))))
                .style(iced::widget::button::text);

                let btn_row = row![
                    button(label)
                        .on_press(Message::SelectArtist(artist.clone()))
                        .style(iced::widget::button::text)
                        .width(Length::Fill)
                        .padding([6, 12]),
                    context_btn,
                    Space::with_width(4),
                ]
                .align_y(Alignment::Center);

                let row_widget = mouse_area(btn_row)
                    .on_right_press(Message::ToggleContextMenu(Some(crate::app::ContextMenuTarget::Artist(artist.clone()))));

                if is_selected {
                    container(row_widget).style(theme::selected_row).width(Length::Fill).into()
                } else {
                    container(row_widget).width(Length::Fill).into()
                }
            })
            .collect();

            let is_all_selected = state.selected_artist.is_none() && state.selected_playlist.is_none();
            let label_color = theme::accent();
            let all_btn_row = row![
                button(
                    row![
                        text(crate::ui::icons::ICON_PERSON)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .size(13)
                            .color(label_color),
                        Space::with_width(6),
                        text("All Artists")
                            .color(label_color)
                            .size(13)
                            .font(crate::ui::icons::ui_font_bold()),
                    ].align_y(Alignment::Center)
                )
                .on_press(Message::SelectAllArtists)
                .style(iced::widget::button::text)
                .width(Length::Fill)
                .padding([6, 12])
            ].align_y(Alignment::Center);

            let all_row_widget: Element<'_, Message> = if is_all_selected {
                container(all_btn_row).style(theme::selected_row).width(Length::Fill).into()
            } else {
                container(all_btn_row).width(Length::Fill).into()
            };
            list_items.push(all_row_widget);

            column(list_items)
                .spacing(2)
                .into()
        }
        ViewMode::Albums => {
            let mut list_items: Vec<Element<'_, Message>> = state.albums().into_iter().map(|album| {
                let is_selected = state.selected_album.as_ref() == Some(&album) && state.selected_playlist.is_none();

                let label_color = if is_selected { theme::accent() } else { theme::text() };
                
                let badge_el: Element<'_, Message> = if state.show_achievements_in_ui() {
                    if let Some(a) = crate::stats::get_highest_achievement("Album", &album) {
                        row![
                            Space::with_width(6),
                            iced::widget::image(crate::ui::icons::award_handle("All-Time", &a.tier))
                                .width(iced::Length::Fixed(12.0))
                                .height(iced::Length::Fixed(12.0)),
                        ].into()
                    } else {
                        Space::with_width(0).into()
                    }
                } else {
                    Space::with_width(0).into()
                };

                let mut label_row = row![
                    text(crate::ui::icons::ICON_CD)
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .size(13)
                        .color(label_color),
                    Space::with_width(6),
                    text(album.clone())
                        .color(label_color)
                        .size(13)
                        .font(crate::ui::icons::ui_font_for(&album))
                        .shaping(crate::ui::icons::shaping_for(&album)),
                ].align_y(Alignment::Center);

                label_row = label_row.push(badge_el);
                let label: Element<Message> = label_row.into();

                let context_btn = button(
                    text("\u{f142}")
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .color(theme::overlay0())
                        .size(13)
                )
                .on_press(Message::ToggleContextMenu(Some(crate::app::ContextMenuTarget::Album(album.clone()))))
                .style(iced::widget::button::text);

                let btn_row = row![
                    button(label)
                        .on_press(Message::SelectAlbum(album.clone()))
                        .style(iced::widget::button::text)
                        .width(Length::Fill)
                        .padding([6, 12]),
                    context_btn,
                    Space::with_width(4),
                ]
                .align_y(Alignment::Center);

                let row_widget = mouse_area(btn_row)
                    .on_right_press(Message::ToggleContextMenu(Some(crate::app::ContextMenuTarget::Album(album.clone()))));

                if is_selected {
                    container(row_widget).style(theme::selected_row).width(Length::Fill).into()
                } else {
                    container(row_widget).width(Length::Fill).into()
                }
            })
            .collect();

            let is_all_selected = state.selected_album.is_none() && state.selected_playlist.is_none();
            let label_color = theme::accent();
            let all_btn_row = row![
                button(
                    row![
                        text(crate::ui::icons::ICON_CD)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .size(13)
                            .color(label_color),
                        Space::with_width(6),
                        text("All Albums")
                            .color(label_color)
                            .size(13)
                            .font(crate::ui::icons::ui_font_bold()),
                    ].align_y(Alignment::Center)
                )
                .on_press(Message::SelectAllAlbums)
                .style(iced::widget::button::text)
                .width(Length::Fill)
                .padding([6, 12])
            ].align_y(Alignment::Center);

            let all_row_widget: Element<'_, Message> = if is_all_selected {
                container(all_btn_row).style(theme::selected_row).width(Length::Fill).into()
            } else {
                container(all_btn_row).width(Length::Fill).into()
            };
            list_items.push(all_row_widget);

            column(list_items)
                .spacing(2)
                .into()
        }
        ViewMode::Genres => {
            let mut list_items: Vec<Element<'_, Message>> = state.genres().into_iter().map(|genre| {
                let is_selected = state.selected_genre.as_ref() == Some(&genre) && state.selected_playlist.is_none();

                let label_color = if is_selected { theme::accent() } else { theme::text() };
                
                let badge_el: Element<'_, Message> = if state.show_achievements_in_ui() {
                    if let Some(a) = crate::stats::get_highest_achievement("Genre", &genre) {
                        row![
                            Space::with_width(6),
                            iced::widget::image(crate::ui::icons::award_handle("All-Time", &a.tier))
                                .width(iced::Length::Fixed(12.0))
                                .height(iced::Length::Fixed(12.0)),
                        ].into()
                    } else {
                        Space::with_width(0).into()
                    }
                } else {
                    Space::with_width(0).into()
                };

                let mut label_row = row![
                    text(crate::ui::icons::ICON_TAG)
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .size(13)
                        .color(label_color),
                    Space::with_width(6),
                    text(genre.clone())
                        .color(label_color)
                        .size(13)
                        .font(crate::ui::icons::ui_font_for(&genre))
                        .shaping(crate::ui::icons::shaping_for(&genre)),
                ].align_y(Alignment::Center);

                label_row = label_row.push(badge_el);
                let label: Element<Message> = label_row.into();

                let btn = button(label)
                    .on_press(Message::SelectGenre(genre.clone()))
                    .style(iced::widget::button::text)
                    .width(Length::Fill)
                    .padding([6, 12]);

                if is_selected {
                    container(btn).style(theme::selected_row).width(Length::Fill).into()
                } else {
                    container(btn).width(Length::Fill).into()
                }
            })
            .collect();

            let is_all_selected = state.selected_genre.is_none() && state.selected_playlist.is_none();
            let label_color = theme::accent();
            let all_btn_row = row![
                button(
                    row![
                        text(crate::ui::icons::ICON_TAG)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .size(13)
                            .color(label_color),
                        Space::with_width(6),
                        text("All Genres")
                            .color(label_color)
                            .size(13)
                            .font(crate::ui::icons::ui_font_bold()),
                    ].align_y(Alignment::Center)
                )
                .on_press(Message::SelectAllGenres)
                .style(iced::widget::button::text)
                .width(Length::Fill)
                .padding([6, 12])
            ].align_y(Alignment::Center);

            let all_row_widget: Element<'_, Message> = if is_all_selected {
                container(all_btn_row).style(theme::selected_row).width(Length::Fill).into()
            } else {
                container(all_btn_row).width(Length::Fill).into()
            };
            list_items.push(all_row_widget);

            column(list_items)
                .spacing(2)
                .into()
        }
    };




    let render_playlist_item = |name: String, is_auto: bool| -> Element<'_, Message> {
        let is_selected = state.selected_playlist.as_ref() == Some(&name);

        let icon_str = if name == "Liked Songs" {
            crate::ui::icons::ICON_HEART
        } else if name == "Most Played" {
            crate::ui::icons::ICON_PODIUM
        } else if name == "Recently Played" {
            "\u{f017}"
        } else {
            crate::ui::icons::ICON_MUSIC
        };

        let is_custom = !is_auto;

        let label_text = text(name.clone())
            .color(if is_selected { theme::accent() } else if is_auto { theme::subtext() } else { theme::text() })
            .font(if is_auto {
                crate::ui::icons::ui_font_for_bold(&name)
            } else {
                crate::ui::icons::ui_font_for(&name)
            })
            .shaping(crate::ui::icons::shaping_for(&name))
            .size(14);

        let label_container = container(label_text)
            .width(Length::Fill)
            .clip(true);

        let label_row = row![
            text(icon_str)
                .font(crate::ui::icons::NERD_FONT_MONO)
                .color(if is_selected { theme::accent() } else { theme::overlay0() })
                .size(14),
            Space::with_width(8),
            label_container,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let is_hovered = state.hovered_playlist.as_ref() == Some(&name);

        let btn = if is_custom {
            let rename_btn = button(
                text("\u{f044}")
                    .font(crate::ui::icons::NERD_FONT_MONO)
                    .color(theme::overlay0())
                    .size(12)
            )
            .on_press(Message::OpenPlaylistDialog(PlaylistDialogMode::Rename(name.clone())))
            .style(iced::widget::button::text);

            let delete_btn = button(
                text("\u{f1f8}")
                    .font(crate::ui::icons::NERD_FONT_MONO)
                    .color(theme::red())
                    .size(12)
            )
            .on_press(Message::DeletePlaylist(name.clone()))
            .style(iced::widget::button::text);

            let mut action_row = row![
                button(label_row)
                    .on_press(Message::SelectPlaylist(name.clone()))
                    .style(iced::widget::button::text)
                    .width(Length::Fill)
                    .padding([6, 12])
            ];

            if is_hovered {
                action_row = action_row.push(rename_btn).push(Space::with_width(4)).push(delete_btn).push(Space::with_width(6));
            }

            action_row.align_y(Alignment::Center).width(Length::Fill)
        } else {
            row![
                button(label_row)
                    .on_press(Message::SelectPlaylist(name.clone()))
                    .style(iced::widget::button::text)
                    .width(Length::Fill)
                    .padding([6, 12])
            ]
            .width(Length::Fill)
        };

        let row_container = if is_selected {
            container(btn).style(theme::selected_row).width(Length::Fill)
        } else {
            container(btn).width(Length::Fill)
        };

        mouse_area(row_container)
            .on_enter(Message::HoverPlaylist(Some(name.clone())))
            .on_exit(Message::HoverPlaylist(None))
            .on_right_press(Message::ToggleContextMenu(Some(crate::app::ContextMenuTarget::Playlist(name.clone()))))
            .into()
    };

    let render_smart_playlist_item = |name: String| -> Element<'_, Message> {
        let is_selected = state.selected_playlist.as_ref() == Some(&name);
        let icon_str = "\u{ebcf}";

        let label_text = text(name.clone())
            .color(if is_selected { theme::accent() } else { theme::text() })
            .font(crate::ui::icons::ui_font_for(&name))
            .shaping(crate::ui::icons::shaping_for(&name))
            .size(14);

        let label_container = container(label_text)
            .width(Length::Fill)
            .clip(true);

        let label_row = row![
            text(icon_str)
                .font(crate::ui::icons::NERD_FONT_MONO)
                .color(if is_selected { theme::accent() } else { theme::overlay0() })
                .size(14),
            Space::with_width(8),
            label_container,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let is_hovered = state.hovered_playlist.as_ref() == Some(&name);

        let edit_btn = button(
            text("\u{f044}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .color(theme::overlay0())
                .size(12)
        )
        .on_press(Message::EditSmartPlaylist(name.clone()))
        .style(iced::widget::button::text);

        let delete_btn = button(
            text("\u{f1f8}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .color(theme::red())
                .size(12)
        )
        .on_press(Message::DeleteSmartPlaylist(name.clone()))
        .style(iced::widget::button::text);

        let mut action_row = row![
            button(label_row)
                .on_press(Message::SelectPlaylist(name.clone()))
                .style(iced::widget::button::text)
                .width(Length::Fill)
                .padding([6, 12])
        ];

        if is_hovered {
            action_row = action_row.push(edit_btn).push(Space::with_width(4)).push(delete_btn).push(Space::with_width(6));
        }

        let btn = action_row.align_y(Alignment::Center).width(Length::Fill);

        let row_container = if is_selected {
            container(btn).style(theme::selected_row).width(Length::Fill)
        } else {
            container(btn).width(Length::Fill)
        };

        mouse_area(row_container)
            .on_enter(Message::HoverPlaylist(Some(name.clone())))
            .on_exit(Message::HoverPlaylist(None))
            .on_right_press(Message::ToggleContextMenu(Some(crate::app::ContextMenuTarget::SmartPlaylist(name.clone()))))
            .into()
    };

    let playlist_total_width = state.sidebar_width.round() - 16.0;
    let playlist_available_width = playlist_total_width - 12.0;
    let playlist_tab_width_1 = (playlist_available_width / 3.0).floor();
    let playlist_tab_width_2 = (playlist_available_width / 3.0).floor();
    let playlist_tab_width_3 = playlist_available_width - playlist_tab_width_1 - playlist_tab_width_2;

    let playlist_tab_btn = |tab: crate::app::PlaylistTab, icon: &'static str, width: f32, tooltip_text: &'static str| {
        let is_active = state.playlist_tab == tab && (state.selected_playlist.is_some() || tab == crate::app::PlaylistTab::Smart);
        let btn_icon = text(icon)
            .size(21)
            .font(crate::ui::icons::NERD_FONT_MONO);
        
        let btn = button(container(btn_icon).center_x(Length::Fill).center_y(Length::Fill))
            .on_press(Message::SelectPlaylistTab(tab))
            .width(width)
            .height(28.0)
            .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
                iced::widget::button::Style {
                    background: if is_hovered {
                        Some(iced::Background::Color(theme::with_alpha(theme::surface0(), 0.5)))
                    } else {
                        None
                    },
                    border: iced::Border {
                        radius: 6.0.into(),
                        ..Default::default()
                    },
                    text_color: if is_active {
                        theme::accent()
                    } else if is_hovered {
                        theme::text()
                    } else {
                        theme::subtext()
                    },
                    shadow: iced::Shadow::default(),
                }
            })
            .padding(0);

        let tooltip_content = container(
            text(tooltip_text)
                .size(11)
                .font(crate::ui::icons::ui_font())
                .color(theme::text())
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
        });

        tooltip(btn, tooltip_content, tooltip::Position::Top)
    };

    let playlist_tabs = row![
        playlist_tab_btn(crate::app::PlaylistTab::Playlists, crate::ui::icons::ICON_LIST, playlist_tab_width_1, "User Playlists"),
        playlist_tab_btn(crate::app::PlaylistTab::Autoplaylists, crate::ui::icons::ICON_BOLT, playlist_tab_width_2, "Auto Playlists"),
        playlist_tab_btn(crate::app::PlaylistTab::Smart, crate::ui::icons::ICON_WAND, playlist_tab_width_3, "Smart Playlists"),
    ]
    .spacing(6.0)
    .align_y(Alignment::Center);

    let mut playlists_area_col = column![].spacing(6).height(Length::Fill).width(Length::Fill);
    
    if state.playlist_tab == crate::app::PlaylistTab::Playlists {
        let mut user_playlists_col = column![].spacing(2).width(Length::Fill);
        let playlist_order = crate::db::get(|db| db.playlist_order.clone());
        let is_sidebar_dragging = matches!(state.dragging_playlist_sidebar, Some((crate::app::PlaylistTab::Playlists, _)));
        
        for (idx, name) in playlist_order.iter().enumerate() {
            let handle: Element<'_, Message> = mouse_area(
                container(
                    text("\u{f0c9}")
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .color(if state.dragging_playlist_sidebar == Some((crate::app::PlaylistTab::Playlists, idx)) { theme::accent() } else { theme::overlay0() })
                        .size(12)
                ).padding([4, 8])
            )
            .on_press(Message::PlaylistSidebarDragStart(crate::app::PlaylistTab::Playlists, idx))
            .on_release(Message::PlaylistSidebarDragEnd)
            .interaction(iced::mouse::Interaction::Grab)
            .into();

            let row_content = row![handle, render_playlist_item(name.clone(), false)]
                .align_y(Alignment::Center);

            let row_el: Element<'_, Message> = if is_sidebar_dragging {
                mouse_area(row_content)
                    .on_enter(Message::PlaylistSidebarDragOver(crate::app::PlaylistTab::Playlists, idx))
                    .into()
            } else {
                row_content.into()
            };

            user_playlists_col = user_playlists_col.push(row_el);
        }
        
        playlists_area_col = playlists_area_col.push(
            container(scrollable(user_playlists_col).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
        );

        let add_playlist_btn = button(
            container(
                row![
                    text("\u{f07b}\u{f067}").font(crate::ui::icons::NERD_FONT_MONO).size(11),
                    Space::with_width(6),
                    text("Create Playlist").size(11).font(crate::ui::icons::ui_font_bold())
                ].align_y(Alignment::Center)
            ).center_x(Length::Fill)
        )
        .on_press(Message::OpenPlaylistDialog(PlaylistDialogMode::Create))
        .style(theme::secondary_button)
        .padding([4, 12])
        .width(Length::Fill);

        playlists_area_col = playlists_area_col.push(add_playlist_btn);
    } else if state.playlist_tab == crate::app::PlaylistTab::Autoplaylists {
        let mut auto_playlists_col = column![].spacing(2).width(Length::Fill);
        auto_playlists_col = auto_playlists_col.push(render_playlist_item("Liked Songs".to_string(), true));
        auto_playlists_col = auto_playlists_col.push(render_playlist_item("Recently Played".to_string(), true));
        auto_playlists_col = auto_playlists_col.push(render_playlist_item("Most Played".to_string(), true));
        auto_playlists_col = auto_playlists_col.push(render_playlist_item("New Music".to_string(), true));

        playlists_area_col = playlists_area_col.push(
            container(scrollable(auto_playlists_col).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
        );
    } else {
        let mut smart_playlists_col = column![].spacing(2).width(Length::Fill);
        let smart_playlist_order = crate::db::get(|db| db.smart_playlist_order.clone());
        let is_sidebar_dragging = matches!(state.dragging_playlist_sidebar, Some((crate::app::PlaylistTab::Smart, _)));

        for (idx, name) in smart_playlist_order.iter().enumerate() {
            let handle: Element<'_, Message> = mouse_area(
                container(
                    text("\u{f0c9}")
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .color(if state.dragging_playlist_sidebar == Some((crate::app::PlaylistTab::Smart, idx)) { theme::accent() } else { theme::overlay0() })
                        .size(12)
                ).padding([4, 8])
            )
            .on_press(Message::PlaylistSidebarDragStart(crate::app::PlaylistTab::Smart, idx))
            .on_release(Message::PlaylistSidebarDragEnd)
            .interaction(iced::mouse::Interaction::Grab)
            .into();

            let row_content = row![handle, render_smart_playlist_item(name.clone())]
                .align_y(Alignment::Center);

            let row_el: Element<'_, Message> = if is_sidebar_dragging {
                mouse_area(row_content)
                    .on_enter(Message::PlaylistSidebarDragOver(crate::app::PlaylistTab::Smart, idx))
                    .into()
            } else {
                row_content.into()
            };

            smart_playlists_col = smart_playlists_col.push(row_el);
        }

        playlists_area_col = playlists_area_col.push(
            container(scrollable(smart_playlists_col).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
        );

        let add_smart_playlist_btn = button(
            container(
                row![
                    text("\u{ebcf}").font(crate::ui::icons::NERD_FONT_MONO).size(11),
                    Space::with_width(6),
                    text("Create Smart Playlist").size(11).font(crate::ui::icons::ui_font_bold())
                ].align_y(Alignment::Center)
            ).center_x(Length::Fill)
        )
        .on_press(Message::NewSmartPlaylist)
        .style(theme::secondary_button)
        .padding([4, 12])
        .width(Length::Fill);

        playlists_area_col = playlists_area_col.push(add_smart_playlist_btn);
    }

    let playlist_drag_handle = mouse_area(
        container(Space::new(Length::Fill, Length::Fixed(1.0)))
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| iced::widget::container::Style {
                background: Some(iced::Background::Color(if state.dragging_playlist_split || state.is_hovering_playlist_resizer { theme::accent() } else { theme::surface0() })),
                ..Default::default()
            })
    )
    .on_press(Message::PlaylistDragStart)
    .on_enter(Message::HoverPlaylistResizer(true))
    .on_exit(Message::HoverPlaylistResizer(false))
    .interaction(iced::mouse::Interaction::ResizingVertically);

    let sidebar_items_hover = mouse_area(scrollable(sidebar_items))
        .on_enter(Message::HoverSidebarList(true))
        .on_exit(Message::HoverSidebarList(false));

    let mut sidebar_items_col = column![sidebar_items_hover];
    if !state.hidden_artists_albums.is_empty() {
        let restore_btn = button(
            text("Restore Hidden Items")
                .size(11)
                .color(theme::accent())
        )
        .on_press(Message::RestoreHiddenItems)
        .style(iced::widget::button::text)
        .padding(4);
        sidebar_items_col = sidebar_items_col.push(Space::with_height(4)).push(restore_btn);
    }

    let _all_category_row: Element<'_, Message> = Space::with_height(0.0).into();

    let sidebar_items_container = container(sidebar_items_col)
        .height(Length::Fill)
        .padding(4)
        .style(theme::sidebar_list);

    let top_sidebar = container(
        column![
            filter_tabs,
            Space::with_height(4),
            permanent_sidebar_search_bar,
            Space::with_height(4),
            sidebar_items_container,
        ]
        .spacing(0)
    )
    .padding(iced::Padding { top: 8.0, right: 8.0, bottom: 6.0, left: 8.0 })
    .width(Length::Fill)
    .height(Length::Fill);

    let bottom_sidebar = container(
        column![
            playlist_tabs,
            Space::with_height(6),
            playlists_area_col,
        ]
        .height(Length::Fill)
        .width(Length::Fill)
    )
    .padding(iced::Padding { top: 6.0, right: 8.0, bottom: 8.0, left: 8.0 })
    .width(Length::Fill)
    .height(Length::Fixed(state.playlist_height));

    container(
        column![
            top_sidebar,
            playlist_drag_handle,
            bottom_sidebar,
        ]
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill)
    )
    .style(theme::sidebar)
    .width(state.sidebar_width.round())
    .height(Length::Fill)
    .into()
}

struct TrackListDependency {
    tracks: Arc<Vec<crate::library::models::Track>>,
    current_track_id: Option<i64>,
    current_track_album: Option<String>,
    pulse_tick: u32,
    is_playing: bool,
    is_paused: bool,
    selected_tracks: Arc<Vec<crate::library::models::Track>>,
    group_by: crate::db::GroupBy,
    sort_column: Option<SortColumn>,
    sort_ascending: bool,
    strings: &'static crate::locale::Strings,
    hovered_album_header: Option<String>,
    visible_start: usize,
    visible_end: usize,
    responsive_columns: Vec<crate::db::TableColumn>,
    dragging_track_index: Option<usize>,
    is_draggable: bool,
}

impl std::hash::Hash for TrackListDependency {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.group_by.hash(state);
        self.sort_column.hash(state);
        self.sort_ascending.hash(state);
        self.current_track_id.hash(state);
        self.current_track_album.hash(state);
        self.pulse_tick.hash(state);
        self.is_playing.hash(state);
        self.is_paused.hash(state);
        self.selected_tracks.len().hash(state);
        self.tracks.len().hash(state);
        self.hovered_album_header.hash(state);
        self.visible_start.hash(state);
        self.visible_end.hash(state);
        self.responsive_columns.hash(state);
        self.dragging_track_index.hash(state);
        self.is_draggable.hash(state);
        Arc::as_ptr(&self.tracks).hash(state);
        Arc::as_ptr(&self.selected_tracks).hash(state);
    }
}

pub fn get_available_track_list_width(state: &AppState) -> f32 {
    let sidebar_visible = state.selected_playlist.is_none();
    let sidebar_w = if sidebar_visible { state.sidebar_width.round() + 6.0 } else { 0.0 };
    
    let is_right_open = state.right_panel_tab.is_some() && state.window_width >= (crate::app::MIN_NON_DRAWER_WIDTH + 600.0);
    let right_w = if is_right_open { 6.0 + state.right_panel_width } else { 0.0 };
    
    state.window_width - sidebar_w - right_w
}

pub fn get_responsive_columns(state: &AppState) -> Vec<crate::db::TableColumn> {
    let (saved_cols, hidden_cols) = crate::db::get(|db| (db.table_columns.clone(), db.hidden_columns.clone()));
    let saved_cols: Vec<crate::db::TableColumn> = saved_cols.into_iter()
        .filter(|c| !hidden_cols.contains(c))
        .collect();
    let available_width = get_available_track_list_width(state) - 24.0;
    
    let hide_priority = &[
        crate::db::TableColumn::DiscNumber,
        crate::db::TableColumn::Plays,
        crate::db::TableColumn::DatePlayed,
        crate::db::TableColumn::Genre,
        crate::db::TableColumn::Liked,
        crate::db::TableColumn::Year,
        crate::db::TableColumn::Album,
        crate::db::TableColumn::Artist,
        crate::db::TableColumn::TrackNumber,
    ];
    
    let mut visible_cols = saved_cols.clone();
    
    let calc_width = |cols: &[crate::db::TableColumn]| -> f32 {
        let mut total_fixed = 0.0;
        let mut fill_count = 0;
        for &col in cols {
            match col {
                crate::db::TableColumn::TrackNumber => total_fixed += 30.0,
                crate::db::TableColumn::Liked => total_fixed += 40.0,
                crate::db::TableColumn::Plays => total_fixed += 40.0,
                crate::db::TableColumn::Year => total_fixed += 50.0,
                crate::db::TableColumn::DiscNumber => total_fixed += 50.0,
                crate::db::TableColumn::Duration => total_fixed += 80.0,
                _ => fill_count += 1,
            }
        }
        let spacing = if cols.is_empty() { 0.0 } else { (cols.len() - 1) as f32 * 12.0 };
        total_fixed + (fill_count as f32 * 80.0) + spacing
    };
    
    for &col_to_hide in hide_priority {
        if calc_width(&visible_cols) <= available_width {
            break;
        }
        if visible_cols.contains(&col_to_hide) {
            visible_cols.retain(|&c| c != col_to_hide);
        }
    }
    
    if calc_width(&visible_cols) > available_width {
        let mut core_set = Vec::new();
        if saved_cols.contains(&crate::db::TableColumn::Title) {
            core_set.push(crate::db::TableColumn::Title);
        }
        if saved_cols.contains(&crate::db::TableColumn::Duration) {
            core_set.push(crate::db::TableColumn::Duration);
        }
        visible_cols = core_set;
    }
    
    if state.is_draggable_playlist_view() {
        visible_cols.retain(|&c| c != crate::db::TableColumn::TrackNumber);
    }
    
    visible_cols
}

fn track_list_view(state: &AppState) -> Element<'_, Message> {
    let is_recently_played = state.selected_playlist.as_deref() == Some("Recently Played");
    let group_by = if is_recently_played { crate::db::GroupBy::None } else { state.group_by };

    let table_columns = get_responsive_columns(state);
    let mut header_widgets: Vec<Element<'_, Message>> = Vec::new();
    
    if state.is_draggable_playlist_view() {
        header_widgets.push(iced::widget::Space::with_width(iced::Length::Fixed(28.0)).into());
    }
    
    for col in table_columns {
        let label = col.label();
        let width = col_width(col);
        let sort_col = table_col_to_sort_col(col);
        
        let is_sorted = state.sort_column == Some(sort_col);
        let btn_content: Element<'_, Message> = if is_sorted {
            let arrow = if state.sort_ascending { crate::ui::icons::ICON_SORT_UP } else { crate::ui::icons::ICON_SORT_DOWN };
            row![
                text(label).size(11).font(crate::ui::icons::ui_font_bold()).color(theme::accent()),
                Space::with_width(4),
                text(arrow).size(10).font(crate::ui::icons::NERD_FONT_MONO).color(theme::accent()),
            ].align_y(Alignment::Center).into()
        } else {
            text(label).size(11).font(crate::ui::icons::ui_font_bold()).color(theme::subtext()).into()
        };

        let btn = button(btn_content)
            .style(iced::widget::button::text)
            .padding(0)
            .width(width)
            .on_press(Message::ToggleColumnSort(col));

        let header_area: Element<'_, Message> = mouse_area(btn)
            .on_right_press(Message::ToggleContextMenu(Some(crate::app::ContextMenuTarget::Header(col))))
            .into();

        header_widgets.push(header_area);
    }

    let table_headers = container(
        row(header_widgets)
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([8, 12])
    )
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::mantle())),
        border: iced::Border::default(),
        ..Default::default()
    })
    .width(Length::Fill);

    let pulse_tick = if matches!(state.playback_state, crate::audio::PlaybackState::Playing) {
        (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() / 250) as u32
    } else {
        0
    };

    let is_playing = matches!(state.playback_state, crate::audio::PlaybackState::Playing);
    let is_paused = matches!(state.playback_state, crate::audio::PlaybackState::Paused);

    let track_list_dep = TrackListDependency {
        tracks: state.tracks.clone(),
        current_track_id: state.current_track.as_ref().map(|t| t.id),
        current_track_album: state.current_track.as_ref().map(|t| t.album.clone()),
        pulse_tick,
        is_playing,
        is_paused,
        selected_tracks: state.selected_tracks.clone(),
        group_by,
        sort_column: state.sort_column,
        sort_ascending: state.sort_ascending,
        strings: state.strings,
        hovered_album_header: state.hovered_album_header.clone(),
        visible_start: state.track_list_start,
        visible_end: state.track_list_end,
        responsive_columns: get_responsive_columns(state),
        dragging_track_index: state.dragging_track_index,
        is_draggable: state.is_draggable_playlist_view(),
    };

    let tracklist_scroll = iced::widget::lazy(track_list_dep, move |dep| -> Element<'static, Message> {
        let current_id = dep.current_track_id;
        let id_to_idx: HashMap<i64, usize> = dep.tracks.iter()
            .enumerate()
            .map(|(i, t)| (t.id, i))
            .collect();
        let selected_ids: HashSet<i64> = dep.selected_tracks.iter()
            .map(|t| t.id)
            .collect();
        let mut rows: Vec<Element<Message>> = Vec::new();

        if dep.group_by != crate::db::GroupBy::None {
            let start = dep.visible_start;
            let end = dep.visible_end.min(dep.tracks.len());
            let tracks_in_window = &dep.tracks[start..end];

            let mut groups: Vec<(String, Vec<&crate::library::models::Track>)> = Vec::new();
            for track in tracks_in_window {
                let group_key = match dep.group_by {
                    crate::db::GroupBy::Album => track.album.clone(),
                    crate::db::GroupBy::Artist => track.artist.clone(),
                    crate::db::GroupBy::Genre => track.primary_genre().to_string(),
                    crate::db::GroupBy::Year => track.year.map(|y| y.to_string()).unwrap_or_default(),
                    crate::db::GroupBy::None => unreachable!(),
                };
                if let Some(last) = groups.last_mut() {
                    if last.0 == group_key {
                        last.1.push(track);
                        continue;
                    }
                }
                groups.push((group_key, vec![track]));
            }

            for (group_name, tracks) in groups.into_iter() {
                let n = tracks.len();
                let is_hovered = dep.hovered_album_header.as_ref() == Some(&group_name);
                let is_current_album_playing = match dep.group_by {
                    crate::db::GroupBy::Album => dep.current_track_album.as_deref() == Some(&group_name),
                    _ => false,
                };

                let display_name = if group_name.trim().is_empty() {
                    match dep.group_by {
                        crate::db::GroupBy::Album => "Unknown Album".to_string(),
                        crate::db::GroupBy::Artist => "Unknown Artist".to_string(),
                        crate::db::GroupBy::Genre => "Unknown Genre".to_string(),
                        crate::db::GroupBy::Year => "Unknown Year".to_string(),
                        _ => "Unknown".to_string(),
                    }
                } else {
                    group_name.clone()
                };

                let is_active_playing = is_current_album_playing && dep.is_playing;

                let album_name_btn: Element<'static, Message> = if dep.group_by == crate::db::GroupBy::Album {
                    button(
                        text(display_name.clone())
                            .color(if is_active_playing {
                                theme::accent()
                            } else {
                                theme::text()
                            })
                            .size(13)
                            .font(crate::ui::icons::ui_font_for_bold(&display_name))
                            .shaping(crate::ui::icons::shaping_for(&display_name))
                    )
                    .on_press(Message::ToggleAlbumPlayPause(group_name.clone()))
                    .style(iced::widget::button::text)
                    .padding(0)
                    .into()
                } else {
                    container(
                        text(display_name.clone())
                            .color(theme::text())
                            .size(13)
                            .font(crate::ui::icons::ui_font_for_bold(&display_name))
                            .shaping(crate::ui::icons::shaping_for(&display_name))
                    )
                    .padding(0)
                    .into()
                };

                let play_btn: Element<'static, Message> = if (dep.group_by == crate::db::GroupBy::Album) && (is_current_album_playing || is_hovered) {
                    let btn_color = if is_active_playing {
                        theme::accent()
                    } else {
                        theme::subtext()
                    };

                    let (btn_icon, btn_label) = if is_current_album_playing {
                        if dep.is_playing {
                            if is_hovered {
                                (crate::ui::icons::ICON_PAUSE, "  PAUSE ")
                            } else {
                                (crate::ui::icons::ICON_PAUSE, "  PLAYING ")
                            }
                        } else {
                            if is_hovered {
                                (crate::ui::icons::ICON_PLAY, "  PLAY ALBUM ")
                            } else {
                                (crate::ui::icons::ICON_PLAY, "  PAUSED ")
                            }
                        }
                    } else {
                        (crate::ui::icons::ICON_PLAY, "  PLAY ALBUM ")
                    };

                    button(
                        row![
                            text(btn_icon)
                                .font(crate::ui::icons::NERD_FONT_MONO)
                                .size(13),
                            text(btn_label)
                                .size(13)
                                .font(crate::ui::icons::ui_font_bold()),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center)
                    )
                    .on_press(Message::ToggleAlbumPlayPause(group_name.clone()))
                    .style(move |_, _| iced::widget::button::Style {
                        text_color: btn_color,
                        background: Some(iced::Background::Color(iced::Color::TRANSPARENT)),
                        ..Default::default()
                    })
                    .padding(0)
                    .into()
                } else {
                    Space::with_width(0).into()
                };

                let header = mouse_area(
                    container(
                        row![
                            album_name_btn,
                            Space::with_width(8),
                            play_btn,
                            Space::with_width(Length::Fill),
                            text(dep.strings.track_count(n))
                                .color(theme::overlay0())
                                .size(11),
                        ]
                        .align_y(Alignment::Center)
                        .padding([6, 12]),
                    )
                    .style(if is_active_playing {
                        theme::album_header_active
                    } else {
                        theme::album_header
                    })
                    .width(Length::Fill)
                )
                .on_enter(Message::HoverAlbumHeader(Some(group_name.clone())))
                .on_exit(Message::HoverAlbumHeader(None));

                rows.push(header.into());

                for track in tracks.into_iter() {
                    let idx = id_to_idx.get(&track.id).copied().unwrap_or(0);
                    rows.push(render_track_row(dep, track, idx, true, current_id, &id_to_idx, &selected_ids));
                }
                rows.push(Space::with_height(8).into());
            }
        } else {
            let start = dep.visible_start;
            let end = dep.visible_end.min(dep.tracks.len());
            let tracks_to_render = &dep.tracks[start..end];
            for (offset, track) in tracks_to_render.iter().enumerate() {
                let idx = start + offset;
                rows.push(render_track_row(dep, track, idx, false, current_id, &id_to_idx, &selected_ids));
            }
        }

        mouse_area(
            scrollable(column(rows).spacing(0))
                .id(scrollable::Id::new("tracklist_scroll"))
                .on_scroll(Message::TracklistScrolled)
        )
        .on_enter(Message::HoverTracklist(true))
        .on_exit(Message::HoverTracklist(false))
        .into()
    });





    let filter_options: Element<'_, Message> = if !state.search_query.is_empty() {
        container(
            row![
                checkbox("Title", state.filter_title).on_toggle(|_| Message::ToggleFilterTitle).size(14),
                checkbox("Artist", state.filter_artist).on_toggle(|_| Message::ToggleFilterArtist).size(14),
                checkbox("Album", state.filter_album).on_toggle(|_| Message::ToggleFilterAlbum).size(14),
                checkbox("Genre", state.filter_genre).on_toggle(|_| Message::ToggleFilterGenre).size(14),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
        )
        .padding([4, 12])
        .into()
    } else {
        Space::new(Length::Fixed(0.0), Length::Fixed(0.0)).into()
    };

    let headers: Element<'_, Message> = if state.tracks.is_empty() {
        Space::with_height(0.0).into()
    } else {
        table_headers.into()
    };

    let content_area: Element<'_, Message> = if state.tracks.is_empty() {
        container(
            text(if state.selected_folder.is_some() || state.selected_playlist.is_some() || !state.search_query.is_empty() {
                state.strings.no_tracks_found
            } else {
                state.strings.select_folder
            })
            .color(theme::overlay0())
            .size(15),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        container(tracklist_scroll)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    // Animated Group By Control Overlay
    let hover_progress = state.group_by_state.hover_progress;
    let has_active_grouping = state.group_by != crate::db::GroupBy::None;
    
    // GroupBy option button rendering function
    let make_option_btn = |grouping: crate::db::GroupBy, icon: &'static str, name: &'static str| -> Element<'_, Message> {
        let is_selected = state.group_by == grouping;
        let btn = button(
            container(
                text(icon)
                    .font(crate::ui::icons::NERD_FONT_MONO)
                    .size(22)
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
        )
        .on_press(Message::GroupBySelected(grouping))
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
            let base_color = if is_selected {
                theme::accent()
            } else {
                theme::subtext()
            };
            let text_color = if is_hovered {
                theme::text()
            } else {
                base_color
            };
            iced::widget::button::Style {
                text_color: theme::with_alpha(text_color, hover_progress),
                background: Some(iced::Background::Color(if is_hovered {
                    theme::with_alpha(theme::text(), 0.05)
                } else {
                    iced::Color::TRANSPARENT
                })),
                border: iced::Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .padding(0)
        .width(36.0)
        .height(36.0);

        tooltip(btn, name, iced::widget::tooltip::Position::Top)
            .gap(4.0)
            .style(|_theme: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                border: iced::Border {
                    color: theme::overlay0(),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            })
            .into()
    };

    let option_tray: Element<'_, Message> = if hover_progress > 0.0 {
        let mut row = row![
            make_option_btn(crate::db::GroupBy::Album, crate::ui::icons::ICON_CD, "Album"),
            make_option_btn(crate::db::GroupBy::Artist, crate::ui::icons::ICON_PERSON, "Artist"),
            make_option_btn(crate::db::GroupBy::Genre, crate::ui::icons::ICON_TAG, "Genre"),
            make_option_btn(crate::db::GroupBy::Year, "\u{f073}", "Year"),
        ]
        .spacing(8.0 * hover_progress)
        .align_y(Alignment::Center);

        let separator = container(Space::new(Length::Fixed(1.0), Length::Fixed(20.0)))
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::overlay0())),
                ..Default::default()
            })
            .width(1.0)
            .height(20.0);

        row = row.push(separator);
        
        container(row)
            .align_y(iced::alignment::Vertical::Center)
            .width(Length::Fixed(184.0 * hover_progress))
            .into()
    } else {
        Space::with_width(0.0).into()
    };

    let (base_icon, base_color_normal, base_tooltip, base_action) = if has_active_grouping {
        if state.group_by_state.is_cluster_hovered {
            ("\u{f00d}", theme::red(), "Remove grouping", Message::GroupByCleared)
        } else {
            let icon = match state.group_by {
                crate::db::GroupBy::Album => crate::ui::icons::ICON_CD,
                crate::db::GroupBy::Artist => crate::ui::icons::ICON_PERSON,
                crate::db::GroupBy::Genre => crate::ui::icons::ICON_TAG,
                crate::db::GroupBy::Year => "\u{f073}",
                crate::db::GroupBy::None => unreachable!(),
            };
            let label = match state.group_by {
                crate::db::GroupBy::Album => "Album",
                crate::db::GroupBy::Artist => "Artist",
                crate::db::GroupBy::Genre => "Genre",
                crate::db::GroupBy::Year => "Year",
                crate::db::GroupBy::None => unreachable!(),
            };
            (icon, theme::accent(), label, Message::GroupByCleared)
        }
    } else {
        ("\u{eea8}", theme::subtext(), "Group by...", Message::GroupByHoverEnter)
    };

    let base_btn = button(
        container(
            text(base_icon)
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(22)
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
    )
    .on_press(base_action)
    .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
        let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
        let final_color = if is_hovered {
            if has_active_grouping {
                theme::red()
            } else {
                theme::text()
            }
        } else {
            base_color_normal
        };
        iced::widget::button::Style {
            text_color: final_color,
            background: Some(iced::Background::Color(if is_hovered {
                theme::with_alpha(theme::text(), 0.05)
            } else {
                iced::Color::TRANSPARENT
            })),
            border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .padding(0)
    .width(36.0)
    .height(36.0);

    let base_tooltip_widget = tooltip(base_btn, base_tooltip, iced::widget::tooltip::Position::Top)
        .gap(4.0)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

    let group_by_control = mouse_area(
        container(
            row![
                option_tray,
                base_tooltip_widget
            ]
            .align_y(Alignment::Center)
            .spacing(0)
        )
        .padding(4)
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::mantle())),
            border: iced::Border {
                color: theme::surface0(),
                width: 1.0,
                radius: 6.0.into(),
            },
            shadow: iced::Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                offset: [0.0, 2.0].into(),
                blur_radius: 6.0,
            },
            ..Default::default()
        })
    )
    .on_enter(Message::GroupByHoverEnter)
    .on_exit(Message::GroupByHoverExit);

    let (h1, h2, h3) = if is_playing {
        let tick = state.animation_tick;
        (
            ((tick as f32 * 0.15).sin().abs() * 10.0 + 4.0),
            ((tick as f32 * 0.25).sin().abs() * 10.0 + 4.0),
            ((tick as f32 * 0.1).sin().abs() * 10.0 + 4.0),
        )
    } else {
        (4.0, 10.0, 7.0)
    };

    let bar = |h: f32| {
        container(Space::new(Length::Fixed(3.0), Length::Fixed(h)))
            .style(move |_| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::accent())),
                ..Default::default()
            })
    };

    let eq = row![bar(h1), bar(h2), bar(h3)]
        .spacing(3.0)
        .align_y(Alignment::End)
        .height(16.0);

    let np_btn = button(container(eq).center_x(Length::Fill).center_y(Length::Fill))
        .on_press(Message::ToggleQueuePopover)
        .width(36.0)
        .height(36.0)
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if is_hovered {
                    theme::with_alpha(theme::text(), 0.05)
                } else {
                    iced::Color::TRANSPARENT
                })),
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });

    let np_tooltip_widget = tooltip(np_btn, "Now Playing Queue", iced::widget::tooltip::Position::Top)
        .gap(4.0)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

    let now_playing_floating_control = mouse_area(
        container(np_tooltip_widget)
            .padding(4)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    color: theme::surface0(),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                shadow: iced::Shadow {
                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                    offset: [0.0, 2.0].into(),
                    blur_radius: 6.0,
                },
                ..Default::default()
            })
    );

    // Open Mini Player floating button — sits between the Now Playing queue cue
    // and the Search button, using the same foreground tone as the search icon.
    let mini_player_btn = button(
        container(
            iced::widget::image(crate::ui::icons::mini_player_icon_handle_colored(theme::subtext()))
                .width(22)
                .height(22)
                .content_fit(iced::ContentFit::Contain),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
    )
    .on_press(Message::OpenMiniPlayer)
    .width(36.0)
    .height(36.0)
    .padding(0)
    .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
        let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
        iced::widget::button::Style {
            background: Some(iced::Background::Color(if is_hovered {
                theme::with_alpha(theme::text(), 0.05)
            } else {
                iced::Color::TRANSPARENT
            })),
            border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            text_color: if is_hovered { theme::text() } else { theme::subtext() },
            ..Default::default()
        }
    });

    let mini_player_tooltip_widget = tooltip(mini_player_btn, "Open Mini Player", iced::widget::tooltip::Position::Top)
        .gap(4.0)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

    let floating_mini_player_control = mouse_area(
        container(mini_player_tooltip_widget)
            .padding(4)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    color: theme::surface0(),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                shadow: iced::Shadow {
                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                    offset: [0.0, 2.0].into(),
                    blur_radius: 6.0,
                },
                ..Default::default()
            })
    );

    let floating_search_control: Element<'_, Message> = if state.show_song_search {
        let search_clear_btn: Element<'_, Message> = button(
            text("\u{f00d}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(13)
                .color(theme::red())
        )
        .on_press(Message::ToggleSongSearch)
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                text_color: if is_hovered {
                    theme::text()
                } else {
                    theme::red()
                },
                ..Default::default()
            }
        })
        .padding(4)
        .into();

        let search_input = row![
            text_input("Search Songs...", &state.search_query)
                .id(iced::widget::text_input::Id::new("song_search_input"))
                .on_input(Message::SearchChanged)
                .padding(5)
                .size(13)
                .width(Length::Fill),
            search_clear_btn
        ]
        .align_y(Alignment::Center)
        .spacing(6)
        .width(Length::Fill);

        mouse_area(
            container(search_input)
                .width(Length::Fixed(360.0))
                .height(Length::Fixed(44.0))
                .padding(iced::Padding { top: 4.0, right: 10.0, bottom: 4.0, left: 10.0 })
                .align_y(iced::alignment::Vertical::Center)
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::mantle())),
                    border: iced::Border {
                        color: theme::surface0(),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    shadow: iced::Shadow {
                        color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                        offset: [0.0, 2.0].into(),
                        blur_radius: 6.0,
                    },
                    ..Default::default()
                })
        )
        .into()
    } else {
        let search_btn = button(
            container(
                text("\u{f002}")
                    .font(crate::ui::icons::NERD_FONT_MONO)
                    .size(22)
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
        )
        .on_press(Message::ToggleSongSearch)
        .width(36.0)
        .height(36.0)
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if is_hovered {
                    theme::with_alpha(theme::text(), 0.05)
                } else {
                    iced::Color::TRANSPARENT
                })),
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                text_color: if is_hovered { theme::text() } else { theme::subtext() },
                ..Default::default()
            }
        });

        let search_tooltip_widget = tooltip(search_btn, "Search Songs", iced::widget::tooltip::Position::Top)
            .gap(4.0)
            .style(|_theme: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                border: iced::Border {
                    color: theme::overlay0(),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });

        mouse_area(
            container(search_tooltip_widget)
                .padding(4)
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::mantle())),
                    border: iced::Border {
                        color: theme::surface0(),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    shadow: iced::Shadow {
                        color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                        offset: [0.0, 2.0].into(),
                        blur_radius: 6.0,
                    },
                    ..Default::default()
                })
        )
        .into()
    };

    // Settings floating button
    let settings_btn = button(
        container(
            text("\u{f013}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(22)
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
    )
    .on_press(Message::OpenSettings)
    .width(36.0)
    .height(36.0)
    .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
        let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
        iced::widget::button::Style {
            background: Some(iced::Background::Color(if is_hovered {
                theme::with_alpha(theme::text(), 0.05)
            } else {
                iced::Color::TRANSPARENT
            })),
            border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            text_color: if is_hovered { theme::text() } else { theme::subtext() },
            ..Default::default()
        }
    });

    let settings_tooltip_widget = tooltip(settings_btn, "Settings", iced::widget::tooltip::Position::Top)
        .gap(4.0)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

    let floating_settings_control = mouse_area(
        container(settings_tooltip_widget)
            .padding(4)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    color: theme::surface0(),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                shadow: iced::Shadow {
                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                    offset: [0.0, 2.0].into(),
                    blur_radius: 6.0,
                },
                ..Default::default()
            })
    );

    // Achievements/Stats floating button
    let stats_btn = button(
        container(
            text(crate::ui::icons::ICON_TROPHY)
                .font(crate::ui::icons::NERD_FONT_MONO)
                .size(22)
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
    )
    .on_press(Message::ShowPeriodBreakdown(0))
    .width(36.0)
    .height(36.0)
    .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
        let is_hovered = status == iced::widget::button::Status::Hovered || status == iced::widget::button::Status::Pressed;
        iced::widget::button::Style {
            background: Some(iced::Background::Color(if is_hovered {
                theme::with_alpha(theme::text(), 0.05)
            } else {
                iced::Color::TRANSPARENT
            })),
            border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            text_color: if is_hovered { theme::text() } else { theme::subtext() },
            ..Default::default()
        }
    });

    let stats_tooltip_widget = tooltip(stats_btn, "Achievements & Listening Stats", iced::widget::tooltip::Position::Top)
        .gap(4.0)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

    let floating_stats_control = mouse_area(
        container(stats_tooltip_widget)
            .padding(4)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::mantle())),
                border: iced::Border {
                    color: theme::surface0(),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                shadow: iced::Shadow {
                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                    offset: [0.0, 2.0].into(),
                    blur_radius: 6.0,
                },
                ..Default::default()
            })
    );

    // Pre-Wrapped 5-Day Countdown (Dec 27–31, compact gift icon) OR Jan 1–14 Wrapped floating pill next to Stats & Settings
    let group_by_right_offset = if state.wrapped_countdown.is_some() {
        168.0
    } else if state.wrapped_banner_year.is_some() {
        276.0
    } else {
        116.0
    };

    let mut overlay_stack = stack![
        content_area,
        container(now_playing_floating_control)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 12.0, left: 12.0 }),
        container(floating_mini_player_control)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 12.0, left: 64.0 }),
        container(floating_search_control)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 12.0, left: 116.0 }),
        container(group_by_control)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding { top: 0.0, right: group_by_right_offset, bottom: 12.0, left: 0.0 }),
        container(floating_stats_control)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding { top: 0.0, right: 64.0, bottom: 12.0, left: 0.0 }),
        container(floating_settings_control)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding { top: 0.0, right: 12.0, bottom: 12.0, left: 0.0 }),
    ];

    if let Some(cd) = state.wrapped_countdown {
        let gold = iced::Color::from_rgb(0.98, 0.80, 0.28);
        let accent = theme::accent();
        let pill_col = if cd.days_remaining <= 1 { gold } else { accent };
        let pulsing = state.wrapped_countdown_pulse;
        let pulse = if pulsing {
            crate::wrapped::countdown_pulse_intensity(state.wrapped_countdown_pulse_tick)
        } else {
            0.0
        };
        let icon_col = if pulsing {
            theme::lerp_color(theme::overlay0(), accent, 0.25 + 0.75 * pulse)
        } else {
            pill_col
        };
        let border_col = if pulsing {
            theme::with_alpha(accent, 0.25 + 0.75 * pulse)
        } else {
            pill_col
        };
        let cd_tooltip_text = if cd.days_remaining == 1 {
            "1 day to go!".to_string()
        } else {
            format!("{} days to go", cd.days_remaining)
        };

        let cd_btn = button(
            container(
                text(crate::ui::icons::ICON_GIFT)
                    .font(crate::ui::icons::NERD_FONT_MONO)
                    .size(16)
                    .color(icon_col),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        )
        .on_press(Message::OpenWrappedCountdown)
        .width(36.0)
        .height(36.0)
        .padding(0)
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered
                || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if is_hovered {
                    theme::with_alpha(icon_col, 0.16)
                } else {
                    iced::Color::TRANSPARENT
                })),
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                text_color: if is_hovered { icon_col } else { theme::text() },
                ..Default::default()
            }
        });

        let cd_tooltip = tooltip(
            cd_btn,
            text(cd_tooltip_text).size(12).color(theme::text()),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4.0)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

        let floating_cd_control = mouse_area(
            container(cd_tooltip)
                .padding(4)
                .style(move |_: &iced::Theme| -> iced::widget::container::Style {
                    let shadow = if pulsing {
                        iced::Shadow {
                            color: theme::with_alpha(accent, 0.08 + 0.50 * pulse),
                            offset: [0.0, 0.0].into(),
                            blur_radius: 6.0 + 10.0 * pulse,
                        }
                    } else {
                        iced::Shadow {
                            color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                            offset: [0.0, 2.0].into(),
                            blur_radius: 6.0,
                        }
                    };
                    iced::widget::container::Style {
                        background: Some(iced::Background::Color(theme::mantle())),
                        border: iced::Border {
                            color: border_col,
                            width: 1.5,
                            radius: 6.0.into(),
                        },
                        shadow,
                        ..Default::default()
                    }
                }),
        );

        overlay_stack = overlay_stack.push(
            container(floating_cd_control)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(iced::Padding { top: 0.0, right: 116.0, bottom: 12.0, left: 0.0 }),
        );
    } else if let Some(wrapped_year) = state.wrapped_banner_year {
        let wrapped_btn = button(
            container(
                row![
                    text(crate::ui::icons::ICON_CROWN)
                        .font(crate::ui::icons::NERD_FONT_MONO)
                        .size(16)
                        .color(theme::accent()),
                    Space::with_width(8),
                    text(format!("{wrapped_year} Wrapped"))
                        .font(crate::ui::icons::ui_font_bold())
                        .size(13),
                ]
                .align_y(Alignment::Center),
            )
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding([0, 10]),
        )
        .on_press(Message::OpenWrapped(wrapped_year))
        .width(144.0)
        .height(36.0)
        .padding(0)
        .style(move |_theme: &iced::Theme, status: iced::widget::button::Status| {
            let is_hovered = status == iced::widget::button::Status::Hovered
                || status == iced::widget::button::Status::Pressed;
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if is_hovered {
                    theme::with_alpha(theme::accent(), 0.16)
                } else {
                    iced::Color::TRANSPARENT
                })),
                border: iced::Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                text_color: if is_hovered { theme::accent() } else { theme::text() },
                ..Default::default()
            }
        });

        let wrapped_tooltip = tooltip(
            wrapped_btn,
            text(format!("Open Your {wrapped_year} omaTUNES Wrapped"))
                .size(12)
                .color(theme::text()),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4.0)
        .style(|_theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: iced::Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });

        let floating_wrapped_control = mouse_area(
            container(wrapped_tooltip)
                .padding(4)
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::mantle())),
                    border: iced::Border {
                        color: theme::accent(),
                        width: 1.5,
                        radius: 6.0.into(),
                    },
                    shadow: iced::Shadow {
                        color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.3),
                        offset: [0.0, 2.0].into(),
                        blur_radius: 6.0,
                    },
                    ..Default::default()
                }),
        );

        overlay_stack = overlay_stack.push(
            container(floating_wrapped_control)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(iced::Padding { top: 0.0, right: 116.0, bottom: 12.0, left: 0.0 }),
        );
    }

    let content_area: Element<'_, Message> = overlay_stack
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

    column![
        filter_options,
        headers,
        content_area,
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn render_track_row(
    dep: &TrackListDependency,
    track: &crate::library::models::Track,
    idx: usize,
    grouped: bool,
    current_id: Option<i64>,
    id_to_idx: &HashMap<i64, usize>,
    selected_ids: &HashSet<i64>,
) -> Element<'static, Message> {
    let is_current = current_id == Some(track.id);
    let is_selected_track = selected_ids.contains(&track.id);
    let row_color = if is_current { theme::accent() } else { theme::text() };


    let mut track_no_cover = track.clone();
    track_no_cover.cover_data = None;

    let table_columns = &dep.responsive_columns;
    let mut track_row_widgets: Vec<Element<'static, Message>> = Vec::new();

    if dep.is_draggable {
        let drag_handle = container(
            text("\u{f0c9}")
                .font(crate::ui::icons::NERD_FONT_MONO)
                .color(if dep.dragging_track_index == Some(idx) { theme::accent() } else { theme::overlay0() })
                .size(12)
        ).padding([4, 8]);

        let drag_handle_widget: Element<'static, Message> = mouse_area(drag_handle)
            .on_press(Message::TrackListDragStart(idx))
            .on_release(Message::TrackListDragEnd)
            .interaction(iced::mouse::Interaction::Grab)
            .into();

        track_row_widgets.push(drag_handle_widget);
    }

    for &col in table_columns {
        let width = col_width(col);
        let el: Element<'static, Message> = match col {
            crate::db::TableColumn::TrackNumber => {
                let num_str = track.track_number.map(|n| n.to_string()).unwrap_or_else(|| "·".to_string());
                text(num_str).color(theme::overlay0()).size(13).width(width).into()
            }
            crate::db::TableColumn::Title => {
                text(track.title.clone())
                    .color(row_color)
                    .size(14)
                    .width(width)
                    .font(crate::ui::icons::ui_font_for(&track.title))
                    .shaping(crate::ui::icons::shaping_for(&track.title))
                    .into()
            }
            crate::db::TableColumn::Artist => {
                text(track.artist.clone())
                    .color(theme::subtext())
                    .size(13)
                    .width(width)
                    .font(crate::ui::icons::ui_font_for(&track.artist))
                    .shaping(crate::ui::icons::shaping_for(&track.artist))
                    .into()
            }
            crate::db::TableColumn::Album => {
                text(track.album.clone())
                    .color(theme::subtext())
                    .size(13)
                    .width(width)
                    .font(crate::ui::icons::ui_font_for(&track.album))
                    .shaping(crate::ui::icons::shaping_for(&track.album))
                    .into()
            }
            crate::db::TableColumn::Genre => {
                let genres = track.genres().join(", ");
                text(genres.clone())
                    .color(theme::subtext())
                    .size(13)
                    .width(width)
                    .wrapping(text::Wrapping::None)
                    .font(crate::ui::icons::ui_font_for(&genres))
                    .shaping(crate::ui::icons::shaping_for(&genres))
                    .into()
            }
            crate::db::TableColumn::Year => {
                let yr_str = track.year.map(|y| y.to_string()).unwrap_or_else(|| "·".to_string());
                text(yr_str).color(theme::subtext()).size(13).width(width).into()
            }
            crate::db::TableColumn::DiscNumber => {
                let dc_str = track.disc_number.map(|d| d.to_string()).unwrap_or_else(|| "·".to_string());
                text(dc_str).color(theme::subtext()).size(13).width(width).into()
            }
            crate::db::TableColumn::Duration => {
                text(track.duration_str()).color(theme::subtext()).size(13).width(width).into()
            }
            crate::db::TableColumn::Plays => {
                text(track.play_count.to_string()).color(theme::subtext()).size(13).width(width).into()
            }
            crate::db::TableColumn::DatePlayed => {
                let dp_str = track.date_played.clone().unwrap_or_else(|| "·".to_string());
                text(dp_str).color(theme::subtext()).size(13).width(width).into()
            }
            crate::db::TableColumn::Liked => {
                let like_color = if track.liked { theme::red() } else { theme::overlay0() };
                container(
                    button(
                        text(crate::ui::icons::ICON_HEART)
                            .font(crate::ui::icons::NERD_FONT_MONO)
                            .color(like_color)
                            .size(13)
                    )
                    .on_press(Message::ToggleLikeTrack(track.clone()))
                    .style(iced::widget::button::text)
                )
                .width(width)
                .center_x(width)
                .into()
            }
        };
        track_row_widgets.push(el);
    }

    let track_row = row(track_row_widgets)
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([5, 12]);

    let current_idx = id_to_idx.get(&track.id).copied();
    let prev_selected = current_idx
        .and_then(|idx| if idx > 0 { dep.tracks.get(idx - 1) } else { None })
        .map(|prev_t| {
            let same_album = !grouped || prev_t.album == track.album;
            same_album && selected_ids.contains(&prev_t.id)
        })
        .unwrap_or(false);
    let next_selected = current_idx
        .and_then(|idx| dep.tracks.get(idx + 1))
        .map(|next_t| {
            let same_album = !grouped || next_t.album == track.album;
            same_album && selected_ids.contains(&next_t.id)
        })
        .unwrap_or(false);

    let styled = if is_selected_track {
        let radius = iced::border::Radius {
            top_left: if prev_selected { 0.0 } else { 4.0 },
            top_right: if prev_selected { 0.0 } else { 4.0 },
            bottom_left: if next_selected { 0.0 } else { 4.0 },
            bottom_right: if next_selected { 0.0 } else { 4.0 },
        };

        // Base container with background
        let content_container = container(track_row)
            .width(Length::Fill)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                border: iced::Border {
                    color: iced::Color::TRANSPARENT,
                    width: 0.0,
                    radius,
                },
                ..Default::default()
            });

        // Left border overlay
        let left_border_overlay = container(
            container(Space::new(Length::Fixed(1.0), Length::Fill))
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::accent())),
                    ..Default::default()
                })
                .width(1.0)
                .height(Length::Fill)
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 1.0 })
        .align_x(iced::alignment::Horizontal::Left);

        // Right border overlay
        let right_border_overlay = container(
            container(Space::new(Length::Fixed(1.0), Length::Fill))
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(theme::accent())),
                    ..Default::default()
                })
                .width(1.0)
                .height(Length::Fill)
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding { top: 0.0, right: 1.0, bottom: 0.0, left: 0.0 })
        .align_x(iced::alignment::Horizontal::Right);

        let mut s = stack![
            content_container,
            left_border_overlay,
            right_border_overlay,
        ]
        .width(Length::Fill)
        .height(Length::Shrink);

        if !prev_selected {
            let top_border = container(
                container(Space::new(Length::Fill, Length::Fixed(1.0)))
                    .style(move |_: &iced::Theme| iced::widget::container::Style {
                        background: Some(iced::Background::Color(theme::accent())),
                        ..Default::default()
                    })
                    .width(Length::Fill)
                    .height(1.0)
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding { top: 1.0, right: 0.0, bottom: 0.0, left: 0.0 })
            .align_y(iced::alignment::Vertical::Top);
            
            s = s.push(top_border);
        }

        if !next_selected {
            let bottom_border = container(
                container(Space::new(Length::Fill, Length::Fixed(1.0)))
                    .style(move |_: &iced::Theme| iced::widget::container::Style {
                        background: Some(iced::Background::Color(theme::accent())),
                        ..Default::default()
                    })
                    .width(Length::Fill)
                    .height(1.0)
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 2.0, left: 0.0 })
            .align_y(iced::alignment::Vertical::Bottom);
            
            s = s.push(bottom_border);
        }

        container(s).width(Length::Fill)
    } else if is_current {
        container(track_row).style(theme::selected_row).width(Length::Fill)
    } else if idx % 2 == 1 {
        container(track_row)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(
                    theme::lerp_color(theme::mantle(), theme::surface0(), 0.08)
                )),
                ..Default::default()
            })
            .width(Length::Fill)
    } else {
        container(track_row).width(Length::Fill)
    };

    let select_btn = button(styled)
        .on_press(Message::SelectTrack(track.clone()))
        .style(iced::widget::button::text)
        .width(Length::Fill)
        .padding(0);

    let row_target = if dep.selected_tracks.len() > 1 && selected_ids.contains(&track.id) {
        crate::app::ContextMenuTarget::MultipleTracks((*dep.selected_tracks).clone())
    } else {
        crate::app::ContextMenuTarget::Track(track_no_cover)
    };

    let row_content = mouse_area(select_btn)
        .on_right_press(Message::ToggleContextMenu(Some(row_target)));

    if dep.dragging_track_index.is_some() && dep.is_draggable {
        mouse_area(row_content)
            .on_enter(Message::TrackListDragOver(idx))
            .into()
    } else {
        row_content.into()
    }
}

fn col_width(col: crate::db::TableColumn) -> Length {
    match col {
        crate::db::TableColumn::TrackNumber => Length::Fixed(30.0),
        crate::db::TableColumn::Title => Length::FillPortion(3),
        crate::db::TableColumn::Artist => Length::FillPortion(2),
        crate::db::TableColumn::Album => Length::FillPortion(2),
        crate::db::TableColumn::Genre => Length::FillPortion(2),
        crate::db::TableColumn::Year => Length::Fixed(50.0),
        crate::db::TableColumn::DiscNumber => Length::Fixed(50.0),
        crate::db::TableColumn::Duration => Length::Fixed(80.0),
        crate::db::TableColumn::Plays => Length::Fixed(40.0),
        crate::db::TableColumn::DatePlayed => Length::FillPortion(2),
        crate::db::TableColumn::Liked => Length::Fixed(40.0),
    }
}

pub fn table_col_to_sort_col(col: crate::db::TableColumn) -> SortColumn {
    match col {
        crate::db::TableColumn::TrackNumber => SortColumn::TrackNumber,
        crate::db::TableColumn::Title => SortColumn::Title,
        crate::db::TableColumn::Artist => SortColumn::Artist,
        crate::db::TableColumn::Album => SortColumn::Album,
        crate::db::TableColumn::Genre => SortColumn::Genre,
        crate::db::TableColumn::Year => SortColumn::Year,
        crate::db::TableColumn::DiscNumber => SortColumn::DiscNumber,
        crate::db::TableColumn::Duration => SortColumn::Duration,
        crate::db::TableColumn::Plays => SortColumn::Plays,
        crate::db::TableColumn::DatePlayed => SortColumn::DatePlayed,
        crate::db::TableColumn::Liked => SortColumn::Liked,
    }
}


