//! Shared widgets ported from `apps/draction-desktop/src/components/ui/*` and
//! `components/settings/*`.
//!
//! Each widget mirrors the React markup's geometry and colors but is drawn with
//! iced primitives: rounded containers stand in for Tailwind classes, and small
//! `canvas` programs draw the circles the React app renders with `rounded-full`.

pub mod buttons;
pub mod card;
pub mod dialog;
pub mod nav_item;
pub mod pill;
pub mod settings;
pub mod status_dot;
pub mod switch;
pub mod toast;

use iced::Element;

use crate::app::Message;
use crate::theme::Tokens;

/// Convenience alias so widget signatures stay readable.
pub type El<'a> = Element<'a, Message>;

/// Draw a filled circle of `radius` logical pixels.
///
/// The React app uses `rounded-full` on 8px status dots and 6px API dots; iced
/// has no circle container, so a tiny canvas program is the honest equivalent.
pub fn circle<'a>(radius: f32, color: iced::Color) -> El<'a> {
    iced::widget::canvas(Dot { radius, color }).into()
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
