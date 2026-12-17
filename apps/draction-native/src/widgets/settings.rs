//! Settings pane building blocks — ported from `components/settings/*`.
//!
//! [`pane_header`], [`section`] and [`row`] mirror the React layout geometry
//! (Tailwind classes noted per widget); [`select`] wraps iced's `pick_list`
//! in the React `Select` styling.

use std::fmt;

use iced::widget::{Column, Row, container, mouse_area, pick_list, text};
use iced::{Alignment, Background, Border, Fill, Padding, Shadow};

use crate::app::Message;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::El;

/// One option of a [`select`]: the stored `value` and the shown `label`.
///
/// `pick_list` renders the selected item through `ToString`, so the label is
/// what the closed control shows while the value is what settings store.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectOption {
    /// The raw settings value, e.g. `"dark"`.
    pub value: String,
    /// The translated label, e.g. `"Dark"`.
    pub label: String,
}

impl fmt::Display for SelectOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// The pane heading: `mb-5` header with an 18px title and a 13px subtitle.
pub fn pane_header<'a>(
    tokens: &'a Tokens,
    title: String,
    subtitle: Option<String>,
) -> El<'a> {
    let mut header = Column::new().spacing(spacing::XS).width(Fill);
    header = header.push(
        text(title)
            .size(type_scale::XL)
            .color(tokens.palette.text),
    );
    if let Some(subtitle) = subtitle {
        header = header.push(
            text(subtitle)
                .size(type_scale::MD)
                .color(tokens.palette.text_muted),
        );
    }

    container(header)
        // `mb-5`.
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: 20.0,
            left: 0.0,
        })
        .width(Fill)
        .into()
}

/// A titled group of rows: `mb-7` section with a rounded, bordered body.
pub fn section<'a>(
    tokens: &'a Tokens,
    title: String,
    desc: Option<String>,
    body: El<'a>,
) -> El<'a> {
    let mut head = Column::new().spacing(3.0).width(Fill);
    head = head.push(
        text(title)
            .size(type_scale::MD)
            .color(tokens.palette.text),
    );
    if let Some(desc) = desc {
        head = head.push(
            text(desc)
                .size(type_scale::SM)
                .color(tokens.palette.text_subtle),
        );
    }

    let border = tokens.palette.border;
    let body = container(body)
        .width(Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.surface)),
            border: Border {
                color: border,
                width: 1.0,
                // `rounded-[10px]`.
                radius: 10.0.into(),
            },
            ..iced::widget::container::Style::default()
        });

    Column::new()
        // `mb-3` between the head and the body.
        .spacing(spacing::MD)
        .push(container(head).width(Fill))
        .push(body)
        // `mb-7`.
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: 28.0,
            left: 0.0,
        })
        .width(Fill)
        .into()
}

/// One labelled control row: `px-4 py-3` with a hairline below, except the
/// last row of a section (`last`).
pub fn row<'a>(
    tokens: &'a Tokens,
    label: String,
    hint: Option<String>,
    last: bool,
    control: El<'a>,
) -> El<'a> {
    let label: El<'a> = text(label)
        .size(type_scale::MD)
        .color(tokens.palette.text)
        .into();
    row_with_label(tokens, label, hint, last, control)
}

/// [`row`] with a label the caller builds, for the mixed-font labels the
/// Safety pane uses (a mono node name followed by prose).
pub fn row_with_label<'a>(
    tokens: &'a Tokens,
    label: El<'a>,
    hint: Option<String>,
    last: bool,
    control: El<'a>,
) -> El<'a> {
    let mut left = Column::new().spacing(3.0).width(Fill);
    left = left.push(label);
    if let Some(hint) = hint {
        left = left.push(
            text(hint)
                // `text-[11.5px]`.
                .size(11.5)
                .color(tokens.palette.text_subtle),
        );
    }

    let content = iced::widget::row![container(left).width(Fill), control]
        // `gap-4`.
        .spacing(spacing::LG)
        .align_y(Alignment::Center)
        .width(Fill);

    let mut block = Column::new()
        .spacing(0.0)
        .width(Fill)
        .push(
            container(content)
                // `px-4 py-3`.
                .padding(Padding {
                    top: radii::MD,
                    right: radii::LG,
                    bottom: radii::MD,
                    left: radii::LG,
                })
                .width(Fill),
        );
    if !last {
        // `border-b border-border`.
        block = block.push(crate::widgets::divider(tokens));
    }

    block.into()
}

/// A styled dropdown: the React `Select` (`rounded-md border-border-strong
/// bg-surface-2 px-2.5 py-1.5 text-[13px]`, min width 140px).
pub fn select<'a>(
    tokens: &'a Tokens,
    options: Vec<SelectOption>,
    selected: &str,
    on_change: impl Fn(String) -> Message + 'a,
) -> El<'a> {
    let selected = options
        .iter()
        .find(|option| option.value == selected)
        .cloned();

    pick_list(options, selected, move |option: SelectOption| {
        on_change(option.value.clone())
    })
    .text_size(type_scale::MD)
    .width(140.0)
    .padding(Padding {
        top: 6.0,
        right: 10.0,
        bottom: 6.0,
        left: 10.0,
    })
    .style(move |_, _| pick_list::Style {
        text_color: tokens.palette.text,
        placeholder_color: tokens.palette.text_subtle,
        handle_color: tokens.palette.text_subtle,
        background: Background::Color(tokens.palette.surface_2),
        border: Border {
            color: tokens.palette.border_strong,
            width: 1.0,
            radius: radii::MD.into(),
        },
    })
    .menu_style(move |_| iced::overlay::menu::Style {
        background: Background::Color(tokens.palette.surface_2),
        border: Border {
            color: tokens.palette.border_strong,
            width: 1.0,
            radius: radii::MD.into(),
        },
        text_color: tokens.palette.text,
        selected_text_color: tokens.accent,
        selected_background: Background::Color(tokens.palette.surface),
        shadow: Shadow::default(),
    })
    .into()
}

/// An editable text field: the React `Input` with `editable`
/// (`rounded-md border-border-strong bg-bg px-2.5 py-[7px] text-[13px]`).
///
/// Every keystroke goes out as [`Message::TextChanged`]; the 600ms debounce,
/// Enter and focus loss are what turn them into a save (see `app_update`).
/// iced has no blur event, so the debounce also covers focus loss.
///
/// `submit` is what Enter sends. A settings field passes
/// [`Message::TextCommit`]; a field that is not a setting — the Safety pane's
/// scope draft — passes its own action.
pub fn text_input<'a>(
    tokens: &'a Tokens,
    value: &str,
    width: f32,
    submit: Message,
    on_change: impl Fn(String) -> Message + 'a,
) -> El<'a> {
    iced::widget::text_input("", value)
        .width(width)
        .size(type_scale::MD)
        .font(crate::theme::mono_font())
        .padding(Padding {
            top: 7.0,
            right: 10.0,
            bottom: 7.0,
            left: 10.0,
        })
        .on_input(on_change)
        .on_submit(submit)
        .style(move |_, _| iced::widget::text_input::Style {
            background: Background::Color(tokens.palette.bg),
            border: Border {
                color: tokens.palette.border_strong,
                width: 1.0,
                radius: radii::MD.into(),
            },
            icon: tokens.palette.text_subtle,
            placeholder: tokens.palette.text_subtle,
            value: tokens.palette.text,
            selection: tokens.palette.tint(tokens.accent, 0.35),
        })
        .into()
}

/// A non-editable text field: the React `Input` without `editable`, which is
/// a styled `div` rather than an `<input>`. Same geometry and colors as
/// [`text_input`], minus the interactivity.
pub fn read_only_input<'a>(tokens: &'a Tokens, value: String, width: f32) -> El<'a> {
    container(
        text(value)
            .size(type_scale::MD)
            .font(crate::theme::mono_font())
            .color(tokens.palette.text),
    )
    .width(width)
    .padding(Padding {
        top: 7.0,
        right: 10.0,
        bottom: 7.0,
        left: 10.0,
    })
    .style(move |_| iced::widget::container::Style {
        background: Some(Background::Color(tokens.palette.bg)),
        border: Border {
            color: tokens.palette.border_strong,
            width: 1.0,
            radius: radii::MD.into(),
        },
        ..iced::widget::container::Style::default()
    })
    .into()
}

/// A segmented toggle: the React `div.flex.rounded-lg.border-border-strong.
/// bg-surface-2.p-0.5` holding two pills.
///
/// Each entry is `(label, active, message)`. The active pill carries
/// `bg-accent text-accent-fg`; the other stays `text-text-muted`.
pub fn segmented<'a>(tokens: &'a Tokens, options: Vec<(String, bool, Message)>) -> El<'a> {
    let mut pills = Row::new().spacing(0.0);

    for (label, active, message) in options {
        let background = if active {
            Some(Background::Color(tokens.accent))
        } else {
            None
        };
        let text_color = if active {
            tokens.accent_fg
        } else {
            tokens.palette.text_muted
        };

        // `rounded-md px-3 py-[5px] text-xs`.
        let pill = container(
            text(label)
                .size(type_scale::SM)
                .color(text_color),
        )
        .padding(Padding {
            top: 5.0,
            right: 12.0,
            bottom: 5.0,
            left: 12.0,
        })
        .style(move |_| iced::widget::container::Style {
            background,
            border: Border {
                radius: radii::MD.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        });

        pills = pills.push(
            mouse_area(pill)
                .on_press(message)
                .interaction(iced::mouse::Interaction::Pointer),
        );
    }

    // `rounded-lg p-0.5`.
    container(pills)
        .padding(Padding::new(2.0))
        .style(move |_| iced::widget::container::Style {
            background: Some(Background::Color(tokens.palette.surface_2)),
            border: Border {
                color: tokens.palette.border_strong,
                width: 1.0,
                radius: radii::LG.into(),
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}