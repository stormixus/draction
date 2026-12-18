//! Modal dialog — ported from `components/ui/Dialog.tsx`.
//!
//! iced has no portal, so the modal is a `stack!` layer: an opaque backdrop
//! that swallows clicks, then the centered card. Escape is handled by the
//! keyboard subscription (`keyboard.rs` maps it to `Shortcut::CloseDialog`).

use iced::widget::{
    Column, Space, column, container, mouse_area, row, stack, text,
};
use iced::{Background, Border, Padding};

use crate::app::Message;
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::El;

/// A dialog frame: header row, optional description, then the body.
pub struct Dialog<'a> {
    tokens: &'a Tokens,
    title: String,
    header_slot: Option<El<'a>>,
    description: Option<String>,
    body: Column<'a, Message>,
}

impl<'a> Dialog<'a> {
    /// Start a dialog titled `title`.
    pub fn new(tokens: &'a Tokens, title: impl Into<String>) -> Self {
        Self {
            tokens,
            title: title.into(),
            header_slot: None,
            description: None,
            body: Column::new(),
        }
    }

    /// Add content next to the title — the status marker in the run detail.
    pub fn header_slot(mut self, slot: El<'a>) -> Self {
        self.header_slot = Some(slot);
        self
    }

    /// Add the muted paragraph below the header.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Append a row to the body.
    pub fn push(mut self, content: El<'a>) -> Self {
        self.body = self.body.push(content);
        self
    }

    /// Render the dialog as a full-window overlay.
    pub fn into_element(self) -> El<'a> {
        let tokens = self.tokens;
        let backdrop = tokens.palette.backdrop();

        // Backdrop: opaque so clicks cannot reach the content underneath, and
        // clicking it closes the dialog like the Radix overlay does.
        let overlay = mouse_area(
            container(Space::new().width(iced::Fill).height(iced::Fill))
                .width(iced::Fill)
                .height(iced::Fill)
                .style(move |_| iced::widget::container::Style {
                    background: Some(Background::Color(backdrop)),
                    ..iced::widget::container::Style::default()
                }),
        )
        .on_press(Message::CloseDialog);

        let centered = container(self.card())
            .width(iced::Fill)
            .height(iced::Fill)
            .center_x(iced::Length::Fill)
            .center_y(iced::Length::Fill);

        stack![overlay, centered]
            .width(iced::Fill)
            .height(iced::Fill)
            .into()
    }

    /// The card: header row, optional description, then the body.
    fn card(self) -> iced::widget::Container<'a, Message> {
        let tokens = self.tokens;

        let close = mouse_area(
            text("×").size(type_scale::XL).color(tokens.palette.text_subtle),
        )
        .on_press(Message::CloseDialog)
        .interaction(iced::mouse::Interaction::Pointer);

        let mut header_items: Vec<El<'a>> = vec![
            text(self.title.clone())
                .size(type_scale::LG)
                .color(tokens.palette.text)
                .into(),
        ];
        if let Some(slot) = self.header_slot {
            header_items.push(slot);
        }

        let header = row![
            container(
                iced::widget::Row::with_children(header_items)
                    .spacing(spacing::MD)
            )
            .width(iced::Fill),
            container(close).padding(Padding::from(radii::XS)),
        ]
        .spacing(spacing::MD)
        .padding(Padding {
            top: radii::MD,
            right: spacing::LG,
            bottom: radii::MD,
            left: spacing::LG,
        })
        .width(iced::Fill)
        .align_y(iced::Alignment::Center);

        let mut body = self.body.spacing(spacing::MD);

        if let Some(description) = &self.description {
            body = body.push(
                text(description.clone())
                    .size(type_scale::SM)
                    .color(tokens.palette.text_muted),
            );
        }

        let content = column![
            header,
            container(body)
                .padding(spacing::LG)
                .width(iced::Fill)
                .align_x(iced::Alignment::Start),
        ]
        .width(iced::Fill);

        container(content)
            .width(spacing::DIALOG)
            .style(move |_| iced::widget::container::Style {
                background: Some(Background::Color(tokens.palette.surface)),
                border: Border {
                    color: tokens.palette.border_strong,
                    width: 1.0,
                    radius: radii::XL.into(),
                },
                ..iced::widget::container::Style::default()
            })
    }
}
