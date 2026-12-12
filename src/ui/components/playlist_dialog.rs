use iced::widget::{button, column, container, row, text, text_input, Space, pick_list};
use iced::{Alignment, Element, Length};

use crate::app::{Message, PlaylistDialogState, PlaylistDialogMode};
use crate::ui::{icons, theme};

pub fn view(state: &PlaylistDialogState) -> Element<'static, Message> {
    let custom_playlists = crate::db::get(|db| db.playlists.keys().cloned().collect::<Vec<String>>());

    let title_text = match &state.mode {
        PlaylistDialogMode::Create => crate::locale::t("Create New Playlist"),
        PlaylistDialogMode::AddTrack(_) => crate::locale::t("Add to Playlist"),
        PlaylistDialogMode::CreateWithTrack(_) => crate::locale::t("Create Playlist with Song"),
        PlaylistDialogMode::Rename(_) => crate::locale::t("Rename Playlist"),
    };

    let mut content = column![
        text(title_text)
            .size(18)
            .font(crate::ui::icons::ui_font_bold())
            .color(theme::accent()),
        Space::with_height(12),
    ];

    match &state.mode {
        PlaylistDialogMode::Create => {
            let name_input = text_input(crate::locale::t("Playlist Name"), &state.name_input)
                .on_input(Message::PlaylistInputChanged)
                .font(icons::ui_font_for(&state.name_input))
                .padding(8);

            content = content.push(text(crate::locale::t("Name")).size(12).color(theme::subtext()))
                .push(name_input)
                .push(Space::with_height(16));
        }
        PlaylistDialogMode::CreateWithTrack(track) => {
            let name_input = text_input(crate::locale::t("Playlist Name"), &state.name_input)
                .on_input(Message::PlaylistInputChanged)
                .font(icons::ui_font_for(&state.name_input))
                .padding(8);

            content = content.push(text(crate::locale::t("Name")).size(12).color(theme::subtext()))
                .push(name_input)
                .push(Space::with_height(8))
                .push(text(crate::locale::tf("Song: {title}", &[("title", &track.title)])).size(11).color(theme::overlay0()).font(icons::ui_font_for(&track.title)))
                .push(Space::with_height(16));
        }
        PlaylistDialogMode::AddTrack(_) => {
            if custom_playlists.is_empty() {
                content = content.push(text(crate::locale::t("No custom playlists found. Create one first!")).size(14).color(theme::red()))
                    .push(Space::with_height(12));
            } else {
                let current_selection = state.selected_playlist.clone().unwrap_or_else(|| custom_playlists[0].clone());
                let select_dropdown = pick_list(
                    custom_playlists.clone(),
                    Some(current_selection.clone()),
                    Message::PlaylistDialogSelect,
                )
                .font(icons::ui_font_for(&current_selection))
                .padding(8)
                .width(402);

                content = content.push(text(crate::locale::t("Select Playlist")).size(12).color(theme::subtext()))
                    .push(select_dropdown)
                    .push(Space::with_height(12));
            }

            content = content.push(Space::with_height(16));
        }
        PlaylistDialogMode::Rename(_) => {
            let name_input = text_input(crate::locale::t("New Playlist Name"), &state.name_input)
                .on_input(Message::PlaylistInputChanged)
                .font(icons::ui_font_for(&state.name_input))
                .padding(8);

            content = content.push(text(crate::locale::t("New Name")).size(12).color(theme::subtext()))
                .push(name_input)
                .push(Space::with_height(16));
        }
    }

    let submit_enabled = match &state.mode {
        PlaylistDialogMode::Create => !state.name_input.trim().is_empty(),
        PlaylistDialogMode::CreateWithTrack(_) => !state.name_input.trim().is_empty(),
        PlaylistDialogMode::AddTrack(_) => state.selected_playlist.is_some() && !custom_playlists.is_empty(),
        PlaylistDialogMode::Rename(_) => !state.name_input.trim().is_empty(),
    };

    let submit_label = match &state.mode {
        PlaylistDialogMode::CreateWithTrack(_) => crate::locale::t("Create Playlist"),
        _ => crate::locale::t("Submit"),
    };

    let submit_btn = if submit_enabled {
        button(text(submit_label).color(theme::base()))
            .on_press(Message::PlaylistDialogSubmit)
            .padding([8, 16])
            .style(theme::primary_button)
    } else {
        button(text(submit_label).color(theme::overlay0()))
            .padding([8, 16])
            .style(|_, _| iced::widget::button::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                text_color: theme::overlay0(),
                border: iced::Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
    };

    let cancel_btn = button(text(crate::locale::t("Cancel")).color(theme::text()))
        .on_press(Message::ClosePlaylistDialog)
        .padding([8, 16])
        .style(theme::secondary_button);

    let half_btn = 195.0;

    let button_block: Element<'static, Message> = match &state.mode {
        PlaylistDialogMode::AddTrack(track) => {
            let create_btn = button(
                row![
                    text(icons::ICON_PLUS)
                        .font(icons::NERD_FONT_MONO)
                        .size(12)
                        .color(theme::subtext()),
                    text(crate::locale::t("  Create new playlist with song"))
                        .size(12)
                        .color(theme::subtext()),
                ]
                .align_y(Alignment::Center),
            )
            .on_press(Message::PlaylistCreateWithTrack(track.clone()))
            .padding([8, 12])
            .style(theme::secondary_button)
            .width(402);

            column![
                create_btn,
                Space::with_height(8),
                row![
                    cancel_btn.width(half_btn),
                    Space::with_width(12),
                    submit_btn.width(half_btn),
                ]
                .align_y(Alignment::Center),
            ]
            .into()
        }
        _ => {
            row![
                cancel_btn.width(half_btn),
                Space::with_width(12),
                submit_btn.width(half_btn),
            ]
            .align_y(Alignment::Center)
            .into()
        }
    };

    let main_col = content.push(button_block)
        .spacing(4)
        .padding(24)
        .width(450);

    container(
        container(main_col)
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
    })
    .into()
}
