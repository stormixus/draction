//! The overlay view's canvas programs: the state glow (a flattened radial
//! behind the feet) and the thin circular progress ring drawn while Draky
//! eats.

use std::f32::consts::PI;

use iced::widget::canvas::path::arc::Elliptical;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::{Color, Radians, Vector};

use crate::app::Message;

/// The state glow: a flattened radial ellipse behind the feet. iced 0.14 has
/// no radial gradient fill and no `Path::ellipse`, so the falloff is built from
/// [`GLOW_RINGS`] stacked ellipses (via the canvas builder) whose alphas
/// accumulate to `GLOW_MAX_ALPHA * intensity * (1 - t^2)`, where `t` is the
/// normalised elliptical radius. The ellipse is sized to stay strictly inside
/// the window on every side, so the glow fades to nothing before the edges and
/// never ends in a hard line at the bottom.
pub(super) struct Glow {
    /// The engine's glow channel, 0..1.
    pub intensity: f32,
    /// Accent or danger, by state.
    pub color: Color,
}

/// The glow's peak alpha at full intensity, per the spec (0.35 max).
const GLOW_MAX_ALPHA: f32 = 0.35;
/// The number of stacked ellipses the radial falloff is built from.
const GLOW_RINGS: usize = 12;
/// The glow ellipse's horizontal radius, as a fraction of the window width.
const GLOW_RX: f32 = 0.42;
/// The glow ellipse's vertical radius, as a fraction of the window height.
/// Flattened (much smaller than [`GLOW_RX`]) so it reads as a ground glow.
const GLOW_RY: f32 = 0.18;
/// The glow ellipse's centre height, as a fraction of the window height. Chosen
/// so `centre + GLOW_RY < 1`: the bottom of the ellipse stays inside the window.
const GLOW_CY: f32 = 0.78;

impl iced::widget::canvas::Program<Message> for Glow {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry<iced::Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = bounds.size().width;
        let height = bounds.size().height;
        // Behind the feet: the sprite is bottom-anchored, so the feet sit near
        // the window's bottom edge. The ellipse is flattened and lifted so its
        // whole extent (centre +/- radius) stays inside the window.
        let center = iced::Point::new(width / 2.0, height * GLOW_CY);
        let rx = width * GLOW_RX;
        let ry = height * GLOW_RY;
        let max_alpha = GLOW_MAX_ALPHA * self.intensity.clamp(0.0, 1.0);

        // Largest ellipse first; each fill adds its share of the falloff so the
        // accumulated alpha at normalised radius t is `max_alpha * (1 - t^2)`.
        for ring in (0..GLOW_RINGS).rev() {
            let inner = (ring + 1) as f32 / GLOW_RINGS as f32;
            let outer = (ring + 2) as f32 / GLOW_RINGS as f32;
            let delta = max_alpha * (outer * outer - inner * inner);
            if delta <= 0.0 {
                continue;
            }
            let path = Path::new(|builder| {
                builder.ellipse(Elliptical {
                    center,
                    radii: Vector::new(rx * inner, ry * inner),
                    rotation: Radians(0.0),
                    start_angle: Radians(0.0),
                    end_angle: Radians(2.0 * PI),
                });
            });
            frame.fill(&path, self.color.scale_alpha(delta));
        }

        vec![frame.into_geometry()]
    }
}

/// The thin circular progress ring drawn around Draky while she eats: a faint
/// full-circle track plus an accent arc sweeping `percent` of the way round,
/// starting at the top.
pub(super) struct ProgressRing {
    /// Percent done, or `None` for the track alone (small files report no
    /// progress).
    pub percent: Option<f64>,
    /// The faint full-circle track.
    pub track: Color,
    /// The accent progress arc.
    pub accent: Color,
    /// Stroke width in logical pixels.
    pub width: f32,
    /// Ring radius in logical pixels.
    pub radius: f32,
}

impl iced::widget::canvas::Program<Message> for ProgressRing {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry<iced::Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();

        // The track: a faint full circle.
        frame.stroke(
            &Path::circle(center, self.radius),
            Stroke::default()
                .with_color(self.track)
                .with_width(self.width),
        );

        // The progress arc, from the top clockwise.
        if let Some(percent) = self.percent {
            let sweep = 2.0 * PI * (percent as f32 / 100.0).clamp(0.0, 1.0);
            let arc = Path::new(|builder| {
                builder.arc(Arc {
                    center,
                    radius: self.radius,
                    start_angle: Radians(-PI / 2.0),
                    end_angle: Radians(-PI / 2.0 + sweep),
                });
            });
            frame.stroke(
                &arc,
                Stroke::default()
                    .with_color(self.accent)
                    .with_width(self.width),
            );
        }

        vec![frame.into_geometry()]
    }
}