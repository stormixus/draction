//! Shared widgets ported from `apps/draction-desktop/src/components/ui/*` and
//! `components/settings/*`.
//!
//! Each widget mirrors the React markup's geometry and colors but is drawn with
//! iced primitives: rounded containers stand in for Tailwind classes, and small
//! `canvas` programs draw the circles the React app renders with `rounded-full`.

pub mod buttons;
pub mod card;
pub mod dialog;
pub mod draction_sprite;
pub mod icons;
pub mod nav_item;
pub mod pill;
pub mod scroll;
pub mod settings;
pub mod status_dot;
pub mod switch;
pub mod toast;

use iced::{Element, Padding};

use crate::app::Message;
use crate::theme::{Tokens, radii, spacing, type_scale};

/// Convenience alias so widget signatures stay readable.
pub type El<'a> = Element<'a, Message>;

/// Wrap `content` in a hover tooltip labelled `label`.
///
/// iced 0.14 has no accessibility layer — no ARIA roles, no screen-reader text
/// and no way to attach a label to a widget — so a tooltip is the only way an
/// icon-only button can explain itself. The bubble carries the app's surface,
/// border and text tokens so it matches the active theme.
pub fn tooltip_label<'a>(tokens: &'a Tokens, content: El<'a>, label: String) -> El<'a> {
    let bubble = iced::widget::container(
        iced::widget::text(label)
            .size(type_scale::SM)
            .color(tokens.palette.text),
    )
    .padding(Padding {
        top: radii::XS,
        right: spacing::SM,
        bottom: radii::XS,
        left: spacing::SM,
    })
    .style(move |_| iced::widget::container::Style {
        background: Some(iced::Background::Color(tokens.palette.surface_2)),
        border: iced::Border {
            color: tokens.palette.border_strong,
            width: 1.0,
            radius: radii::SM.into(),
        },
        ..iced::widget::container::Style::default()
    });

    iced::widget::tooltip(content, bubble, iced::widget::tooltip::Position::Bottom).into()
}

/// Draw a filled circle of `radius` logical pixels.
///
/// The React app uses `rounded-full` on 8px status dots and 6px API dots; iced
/// has no circle container, so a tiny canvas program is the honest equivalent.
///
/// The canvas is sized to the dot's diameter: an unsized canvas defaults to
/// 100x100, which would draw the dot in the middle of an invisible 100px box
/// and squeeze whatever sits next to it.
pub fn circle<'a>(radius: f32, color: iced::Color) -> El<'a> {
    let diameter = radius * 2.0;
    iced::widget::canvas(Dot { radius, color })
        .width(diameter)
        .height(diameter)
        .into()
}

/// The canvas program behind [`circle`].
struct Dot {
    radius: f32,
    color: iced::Color,
}

impl iced::widget::canvas::Program<Message> for Dot {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry<iced::Renderer>> {
        use iced::widget::canvas::{Frame, Path};

        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        frame.fill(&Path::circle(center, self.radius), self.color);
        vec![frame.into_geometry()]
    }
}

/// A horizontal rule used for the sidebar separator.
pub fn divider<'a>(tokens: &'a Tokens) -> El<'a> {
    iced::widget::container(iced::widget::space().width(iced::Fill))
        .height(1)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(tokens.palette.border)),
            ..iced::widget::container::Style::default()
        })
        .into()
}
