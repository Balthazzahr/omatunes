use iced::widget::{button, container, row, text, tooltip};
use iced::{Alignment, Border, Color, Element};

use crate::app::Message;
use crate::audio::PlaybackState;
use crate::ui::{icons, theme};

pub fn playback_controls<'a>(
    state: &PlaybackState,
    shuffle: bool,
    repeat: bool,
    liked: Option<bool>,
    current_track: Option<&crate::library::models::Track>,
) -> Element<'a, Message> {
    playback_controls_impl(
        state,
        shuffle,
        repeat,
        liked,
        current_track,
        true,
        theme::text(),
        theme::overlay0(),
        [8, 20],
        [8, 16],
        8,
        false,
    )
}

/// Mini-player variant of the main playback controls: same flat look, button
/// order QuickShell style (Shuffle, Previous, Play/Pause, Next, Repeat), with
/// caller-supplied icon sizes for responsive mini-window tiers. Like lives
/// beside the track title instead of in the control row.
pub fn playback_controls_mini<'a>(
    state: &PlaybackState,
    shuffle: bool,
    repeat: bool,
    dense: bool,
    nav_icon_size: u16,
    toggle_icon_size: u16,
) -> Element<'a, Message> {
    let play_icon = match state {
        PlaybackState::Playing => icons::ICON_PAUSE,
        _ => icons::ICON_PLAY,
    };

    let tooltip_style = |_theme: &iced::Theme| -> iced::widget::container::Style {
        iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::surface0())),
            border: Border {
                color: theme::overlay0(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }
    };
    let tip = |label: &'static str| {
        container(
            text(label)
                .size(12)
                .font(icons::ui_font())
                .color(theme::text()),
        )
        .padding([4, 8])
        .style(tooltip_style)
    };

    let neutral = Color::from_rgb(0.96, 0.96, 0.98);
    let inactive = Color::from_rgba(0.92, 0.92, 0.96, 0.78);
    let padding = if dense { [8u16, 2] } else { [8u16, 4] };
    let spacing = if dense { 2u16 } else { 4u16 };

    let nav_btn = |icon: &'static str, msg: Message| {
        button(
            text(icon)
                .font(icons::NERD_FONT_MONO)
                .color(neutral)
                .size(nav_icon_size),
        )
        .on_press(msg)
        .style(iced::widget::button::text)
        .padding(padding)
    };
    let toggle_btn = |icon: &'static str, color: Color, msg: Message| {
        button(
            text(icon)
                .font(icons::NERD_FONT_MONO)
                .color(color)
                .size(toggle_icon_size),
        )
        .on_press(msg)
        .style(iced::widget::button::text)
        .padding(padding)
    };

    let shuffle_color = if shuffle { theme::accent() } else { inactive };
    let repeat_color = if repeat { theme::accent() } else { inactive };
    let pos = iced::widget::tooltip::Position::Top;

    row![
        tooltip(
            toggle_btn(icons::ICON_SHUFFLE, shuffle_color, Message::ToggleShuffle),
            tip("Shuffle"),
            pos,
        ),
        tooltip(
            nav_btn(icons::ICON_PREV, Message::PreviousTrack),
            tip("Previous"),
            pos,
        ),
        tooltip(
            nav_btn(play_icon, Message::PlayPause),
            tip(if *state == PlaybackState::Playing {
                "Pause"
            } else {
                "Play"
            }),
            pos,
        ),
        tooltip(
            nav_btn(icons::ICON_NEXT, Message::NextTrack),
            tip("Next"),
            pos,
        ),
        tooltip(
            toggle_btn(icons::ICON_REPEAT, repeat_color, Message::ToggleRepeat),
            tip("Repeat"),
            pos,
        ),
    ]
    .spacing(spacing)
    .align_y(Alignment::Center)
    .into()
}

#[allow(clippy::too_many_arguments)]
fn playback_controls_impl<'a>(
    state: &PlaybackState,
    shuffle: bool,
    repeat: bool,
    liked: Option<bool>,
    current_track: Option<&crate::library::models::Track>,
    include_playlist: bool,
    neutral_color: Color,
    inactive_color: Color,
    nav_padding: [u16; 2],
    toggle_padding: [u16; 2],
    spacing: u16,
    tooltips_above: bool,
) -> Element<'a, Message> {
    let play_icon = match state {
        PlaybackState::Playing => icons::ICON_PAUSE,
        _ => icons::ICON_PLAY,
    };

    let tooltip_style =
        |_theme: &iced::Theme| -> iced::widget::container::Style {
            iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::surface0())),
                border: Border {
                    color: theme::overlay0(),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }
        };

    let tip = |label: &'static str| {
        container(
            text(label)
                .size(12)
                .font(icons::ui_font())
                .color(theme::text()),
        )
        .padding([4, 8])
        .style(tooltip_style)
    };

    let tip_pos = |above: bool| {
        if above {
            iced::widget::tooltip::Position::Top
        } else {
            iced::widget::tooltip::Position::Bottom
        }
    };

    let icon_btn = |icon: &'static str, msg: Message| {
        button(
            text(icon)
                .font(icons::NERD_FONT_MONO)
                .color(neutral_color)
                .size(36),
        )
        .on_press(msg)
        .style(iced::widget::button::text)
        .padding(nav_padding)
    };

    let shuffle_color = if shuffle { theme::accent() } else { inactive_color };
    let repeat_color = if repeat { theme::accent() } else { inactive_color };

    let mut row_children = vec![
        // Previous
        tooltip(
            icon_btn(icons::ICON_PREV, Message::PreviousTrack),
            tip("Previous"),
            tip_pos(tooltips_above),
        )
        .into(),
        // Play / Pause
        tooltip(
            icon_btn(play_icon, Message::PlayPause),
            tip(if *state == PlaybackState::Playing {
                "Pause"
            } else {
                "Play"
            }),
            tip_pos(tooltips_above),
        )
        .into(),
        // Next
        tooltip(
            icon_btn(icons::ICON_NEXT, Message::NextTrack),
            tip("Next"),
            tip_pos(tooltips_above),
        )
        .into(),
        // Shuffle
        tooltip(
            button(
                text(icons::ICON_SHUFFLE)
                    .font(icons::NERD_FONT_MONO)
                    .color(shuffle_color)
                    .size(32),
            )
            .on_press(Message::ToggleShuffle)
            .style(iced::widget::button::text)
            .padding(toggle_padding),
            tip("Shuffle"),
            tip_pos(tooltips_above),
        )
        .into(),
        // Repeat
        tooltip(
            button(
                text(icons::ICON_REPEAT)
                    .font(icons::NERD_FONT_MONO)
                    .color(repeat_color)
                    .size(32),
            )
            .on_press(Message::ToggleRepeat)
            .style(iced::widget::button::text)
            .padding(toggle_padding),
            tip("Repeat"),
            tip_pos(tooltips_above),
        )
        .into(),
    ];

    if let (Some(is_liked), Some(track)) = (liked, current_track) {
        if include_playlist {
            // Add to Playlist
            row_children.push(
                tooltip(
                    button(
                        text(icons::ICON_PLAYLIST_PLUS)
                            .font(icons::NERD_FONT_MONO)
                            .color(theme::overlay0())
                            .size(32),
                    )
                    .on_press(Message::OpenPlaylistDialog(
                        crate::app::PlaylistDialogMode::AddTrack(track.clone()),
                    ))
                    .style(iced::widget::button::text)
                    .padding(toggle_padding),
                    tip("Add to Playlist"),
                    tip_pos(tooltips_above),
                )
                .into(),
            );
        }

        // Like / Unlike
        let like_color = if is_liked { theme::red() } else { inactive_color };
        row_children.push(
            tooltip(
                button(
                    text(icons::ICON_HEART)
                        .font(icons::NERD_FONT_MONO)
                        .color(like_color)
                        .size(32),
                )
                .on_press(Message::ToggleLikeTrack(track.clone()))
                .style(iced::widget::button::text)
                .padding(toggle_padding),
                tip(if is_liked { "Unlike" } else { "Like" }),
                tip_pos(tooltips_above),
            )
            .into(),
        );
    }

    row(row_children)
        .spacing(spacing)
        .align_y(Alignment::Center)
        .into()
}
