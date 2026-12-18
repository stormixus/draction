//! The overlay window view.
//!
//! The overlay is a transparent, undecorated window that shows Draky. This
//! module draws the current [`Pose`] anchored at the bottom of the window so
//! the squash/stretch pivot (the feet) stays planted, and wraps it in a drag
//! area: a left press drags the window, or opens the main window on a double
//! click — `update` decides which, from the press timing.
//!
//! On top of the sprite the BEHAVIOR section draws, while Draky eats, a thin
//! circular progress ring and the percent, plus the file-reaction bubble; and
//! below the character the outcome toast (success/error) with its "Open
//! Draction" link on errors.
//!
//! The window paints no background of its own; the transparent theme (see
//! `main::theme`) lets the desktop show through.

use std::f32::consts::PI;
use std::time::Duration;

use iced::widget::canvas::path::arc::Elliptical;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::widget::{Space, Stack, button, canvas, column, container, image, mouse_area, text};
use iced::{Color, ContentFit, Fill, Padding, Radians, Vector};

use crate::app::{App, Message, draky_scale};
use crate::overlay::anim::{self, Pose};
use crate::overlay::behavior::Phase;
use crate::overlay::phrases;
use crate::overlay::{OverlayToast, TOAST_ENTRANCE, BASE_SIZE};
use crate::theme::{Tokens, type_scale};
use crate::widgets::draction_sprite;
use crate::widgets::El;

/// The sprite's base size in logical pixels at `draky_size` medium. The window
/// is [`BASE_SIZE`] wide; the sprite leaves headroom above the feet.
const SPRITE_BASE: f32 = 240.0;

/// The toast's resting distance from the window's bottom edge (`bottom-2`).
const TOAST_BOTTOM: f32 = 8.0;

/// Render the overlay window content for `state`.
pub fn view(state: &App) -> El<'_> {
    let reduce_motion = state
        .settings
        .as_ref()
        .is_some_and(|s| s.reduce_motion);
    let pose = state.overlay.display_pose(reduce_motion);
    let scale = draky_scale(state.settings.as_ref());
    let window = BASE_SIZE * scale;
    let tokens = state.tokens();

    // The state glow: a soft radial behind the feet, tinted by the state and
    // scaled by the engine's glow channel (0.35 alpha at full intensity). It
    // goes under the sprite; the "z Z" float and the behavior layers go over.
    let mut layers: Vec<El<'_>> = Vec::new();
    if pose.glow >= 0.01 {
        layers.push(glow_layer(
            pose.glow,
            glow_color(state.overlay.state(), tokens),
            window,
        ));
    }

    // The sprite is the drag surface: a left press drags the window.
    let sprite = overlay_sprite(&pose, SPRITE_BASE * scale, window);
    layers.push(mouse_area(sprite).on_press(Message::OverlayPressed).into());

    // The sleep "z Z" float: rises 18 px and fades over 2.4 s, repeating.
    if !reduce_motion && state.overlay.state() == anim::State::Sleep {
        let period = SLEEP_FLOAT_PERIOD.as_secs_f32();
        let phase = (state.overlay.state_elapsed().as_secs_f32() % period) / period;
        layers.push(sleep_float_layer(phase, window));
    }

    // While eating: the progress ring, the percent and the reaction bubble.
    if state.overlay.flow.phase() == Phase::Eating {
        layers.push(
            canvas(ProgressRing {
                percent: state.overlay.progress.as_ref().map(|p| p.percent),
                track: tokens.palette.border_strong,
                accent: tokens.accent,
                width: 3.0,
                radius: window / 2.0 - 10.0,
            })
            .width(window)
            .height(window)
            .into(),
        );
        if let Some(top) = eating_text(state, tokens, window) {
            layers.push(top);
        }
    }

    // The outcome toast, below the character.
    if let Some(toast) = &state.overlay.toast {
        layers.push(toast_layer(toast, window, tokens, state, reduce_motion));
    }

    Stack::with_children(layers).into()
}

/// The reaction bubble and percent, stacked at the top while eating. `None`
/// when there is nothing to show (silent personality and no progress yet).
fn eating_text<'a>(state: &App, tokens: &'a Tokens, window: f32) -> Option<El<'a>> {
    let mut top = column![].spacing(2);
    let mut any = false;
    if let Some(bubble) = &state.overlay.bubble {
        top = top.push(
            text(bubble.clone())
                .size(type_scale::SM)
                .color(tokens.accent),
        );
        any = true;
    }
    if let Some(progress) = &state.overlay.progress {
        top = top.push(
            text(format!("{}%", progress.percent.round() as i64))
                .size(type_scale::SM)
                .color(tokens.accent),
        );
        any = true;
    }
    any.then(|| {
        column![top, Space::new().height(Fill)]
            .align_x(iced::alignment::Horizontal::Center)
            .width(window)
            .height(window)
            .padding(Padding::default().top(8.0))
            .into()
    })
}

/// The outcome toast: a rounded bubble at the bottom that fades in and rises
/// over [`TOAST_ENTRANCE`], with an "Open Draction" link on errors.
fn toast_layer<'a>(
    toast: &'a OverlayToast,
    window: f32,
    tokens: &Tokens,
    state: &App,
    reduce_motion: bool,
) -> El<'a> {
    // The entrance: opacity 0→1 and an 8 px rise over 180 ms. With reduced
    // motion the toast simply appears at its resting place. iced containers
    // have no opacity, so the fade is baked into the colours' alpha.
    let fade = if reduce_motion {
        1.0
    } else {
        (toast.created.elapsed().as_secs_f32() / TOAST_ENTRANCE.as_secs_f32()).clamp(0.0, 1.0)
    };

    let background = if toast.success {
        tokens.palette.success
    } else {
        tokens.palette.danger
    }
    .scale_alpha(0.9 * fade);
    let foreground = Color::WHITE.scale_alpha(fade);

    let mut body = column![].spacing(2);
    body = body.push(
        text(toast.text.clone())
            .size(type_scale::SM)
            .color(foreground),
    );
    if toast.error_link {
        body = body.push(
            button(
                text(phrases::open_draction(state.locale()))
                    .size(type_scale::SM)
                    .color(foreground),
            )
            .style(move |_, _| iced::widget::button::Style {
                text_color: foreground,
                ..iced::widget::button::Style::default()
            })
            .on_press(Message::OverlayOpenMain),
        );
    }

    let bubble = container(body)
        .padding(Padding {
            top: 8.0,
            right: 12.0,
            bottom: 8.0,
            left: 12.0,
        })
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(background)),
            border: iced::Border {
                radius: crate::theme::radii::LG.into(),
                ..iced::Border::default()
            },
            ..iced::widget::container::Style::default()
        });

    // The bottom spacer is the rise: 0 at the entrance, `TOAST_BOTTOM` once it
    // has landed, which lifts the bubble off the window's bottom edge.
    column![
        Space::new().height(Fill),
        bubble,
        Space::new().height(TOAST_BOTTOM * fade),
    ]
    .align_x(iced::alignment::Horizontal::Center)
    .width(window)
    .height(window)
    .into()
}

/// Render `pose` in a `cell` x `cell` box for the snapshot contact sheet: the
/// same bottom-anchored sprite the overlay window draws, at 80% of the cell
/// (the overlay's sprite-to-window ratio).
pub fn pose_cell(pose: &Pose, cell: f32) -> El<'static> {
    overlay_sprite(pose, cell * 0.8, cell)
}

/// Render `pose` as a sprite anchored at the bottom of a `window` px box.
///
/// The image is stretched to `base * sx` by `base * sy` with
/// [`ContentFit::Fill`] (the non-uniform squash) and rotated by `rot_deg`. The
/// frame shows at full opacity: a crossfade would stack two half-transparent
/// frames and let the background through the body. The feet stay planted: the
/// space above the sprite is `window - rotated_height + dy`, so a squash moves
/// the top down while the bottom edge stays at the window's bottom, and `dy`
/// lifts (dy < 0) or sinks (dy > 0) the whole sprite. `dx` shifts it sideways
/// through asymmetric padding on the horizontally centred column.
fn overlay_sprite(pose: &Pose, base: f32, window: f32) -> El<'static> {
    let width = base * pose.sx;
    let height = base * pose.sy;
    let rotation = pose.rot_deg.to_radians();

    let sprite: El<'static> = image(draction_sprite::frame_handle(pose.frame))
        .width(width)
        .height(height)
        .content_fit(ContentFit::Fill)
        .rotation(rotation)
        .into();

    // Horizontal offset: asymmetric padding shifts the centred sprite by dx.
    let sprite = if pose.dx.abs() >= 0.5 {
        container(sprite)
            .padding(Padding {
                left: pose.dx.max(0.0) * 2.0,
                right: (-pose.dx).max(0.0) * 2.0,
                top: 0.0,
                bottom: 0.0,
            })
            .into()
    } else {
        sprite
    };

    // The rotated bounding box is what the column lays out; the sprite rests at
    // the bottom, shifted by dy.
    let rotated_height = width * rotation.sin().abs() + height * rotation.cos().abs();
    let filler = (window - rotated_height + pose.dy).max(0.0);

    column![Space::new().height(filler), sprite]
        .width(window)
        .height(window)
        .align_x(iced::alignment::Horizontal::Center)
        .into()
}

/// The sleep "z Z" float: rises [`SLEEP_FLOAT_RISE`] px and fades over
/// [`SLEEP_FLOAT_PERIOD`], repeating while Draky sleeps.
const SLEEP_FLOAT_PERIOD: Duration = Duration::from_millis(2400);
const SLEEP_FLOAT_RISE: f32 = 18.0;

/// The glow tint for a state: danger for fail and too big, accent otherwise
/// (eating, success and wave glow with the accent).
fn glow_color(state: anim::State, tokens: &Tokens) -> Color {
    match state {
        anim::State::Fail | anim::State::TooBig => tokens.palette.danger,
        _ => tokens.accent,
    }
}

/// The state glow layer: a soft radial behind the feet.
fn glow_layer(intensity: f32, color: Color, window: f32) -> El<'static> {
    canvas(Glow { intensity, color })
        .width(window)
        .height(window)
        .into()
}

/// The sleep "z Z" layer at loop phase `phase` (0..1): a small white "z Z"
/// above the head that rises and fades on a 2.4 s loop.
fn sleep_float_layer(phase: f32, window: f32) -> El<'static> {
    let alpha = 1.0 - phase;
    let rise = SLEEP_FLOAT_RISE * phase;
    column![
        Space::new().height((window * 0.16 - rise).max(0.0)),
        text("z Z")
            .size(type_scale::SM)
            .color(Color::WHITE.scale_alpha(alpha)),
        Space::new().height(Fill),
    ]
    .align_x(iced::alignment::Horizontal::Right)
    .width(window)
    .height(window)
    .padding(Padding {
        right: window * 0.16,
        ..Padding::default()
    })
    .into()
}

/// The overlay's layers for one pose on a `cell` box, for the snapshot GIF
/// stage: the glow (when `glow` is given and the pose carries intensity), the
/// sprite and the sleep float (when `sleep_phase` is given).
pub fn anim_cell(
    pose: &Pose,
    glow: Option<Color>,
    sleep_phase: Option<f32>,
    cell: f32,
) -> El<'static> {
    let mut layers: Vec<El<'static>> = Vec::new();
    if let Some(color) = glow {
        layers.push(glow_layer(pose.glow, color, cell));
    }
    layers.push(pose_cell(pose, cell));
    if let Some(phase) = sleep_phase {
        layers.push(sleep_float_layer(phase, cell));
    }
    Stack::with_children(layers).into()
}

/// The state glow: a flattened radial ellipse behind the feet. iced 0.14 has
/// no radial gradient fill and no `Path::ellipse`, so the falloff is built from
/// [`GLOW_RINGS`] stacked ellipses (via the canvas builder) whose alphas
/// accumulate to `GLOW_MAX_ALPHA * intensity * (1 - t^2)`, where `t` is the
/// normalised elliptical radius. The ellipse is sized to stay strictly inside
/// the window on every side, so the glow fades to nothing before the edges and
/// never ends in a hard line at the bottom.
struct Glow {
    /// The engine's glow channel, 0..1.
    intensity: f32,
    /// Accent or danger, by state.
    color: Color,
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
struct ProgressRing {
    /// Percent done, or `None` for the track alone (small files report no
    /// progress).
    percent: Option<f64>,
    /// The faint full-circle track.
    track: Color,
    /// The accent progress arc.
    accent: Color,
    /// Stroke width in logical pixels.
    width: f32,
    /// Ring radius in logical pixels.
    radius: f32,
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

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::i18n::Locale;
    use crate::overlay::behavior::Personality;

    /// The overlay view builds for the idle state, for eating (ring, percent
    /// and bubble) and for both toast flavours, so a view-time panic cannot
    /// slip through.
    #[test]
    fn the_overlay_view_builds_in_every_behavior_state() {
        // Idle (the launch wave pose).
        let state = App::default();
        let _: El = view(&state);

        // Eating: a reaction bubble and a progress percent.
        let mut state = App::default();
        state.overlay.drop_started(
            Path::new("/tmp/report.pdf"),
            false,
            Personality::Friendly,
            Locale::En,
        );
        state.overlay.ingest_progress(42.0);
        let _: El = view(&state);

        // A success toast and an error toast with the "Open Draction" link.
        for (success, error_link) in [(true, false), (false, true)] {
            let mut state = App::default();
            state.overlay.toast = Some(OverlayToast {
                text: "Yum!".to_string(),
                success,
                error_link,
                created: Instant::now(),
                expires_at: Instant::now() + Duration::from_secs(3),
            });
            let _: El = view(&state);
        }
    }

    /// The progress ring canvas builds with and without a percent.
    #[test]
    fn the_progress_ring_builds_with_and_without_percent() {
        let ring = ProgressRing {
            percent: Some(50.0),
            track: Color::WHITE,
            accent: Color::WHITE,
            width: 3.0,
            radius: 100.0,
        };
        let _: El = iced::widget::canvas(ring).width(220.0).height(220.0).into();

        let track_only = ProgressRing {
            percent: None,
            track: Color::WHITE,
            accent: Color::WHITE,
            width: 3.0,
            radius: 100.0,
        };
        let _: El = iced::widget::canvas(track_only)
            .width(220.0)
            .height(220.0)
            .into();
    }
}
