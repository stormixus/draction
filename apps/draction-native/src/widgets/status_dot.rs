//! The 8px status dot used in run rows and the run detail header.
//!
//! Ported from the `STATUS_DOT` map in `RunsPanel.tsx`.

use crate::theme::Tokens;
use crate::widgets::El;
use crate::widgets::pill::RunStatus;

/// A filled circle the size of the React `h-2 w-2 rounded-full` span.
///
/// `running` pulses in the React app; iced has no CSS animation, so the dot
/// keeps the same color and the run list refreshes on live events instead.
pub fn status_dot<'a>(tokens: &'a Tokens, status: RunStatus) -> El<'a> {
    crate::widgets::circle(4.0, status.dot_color(tokens))
}

/// The 6px sidebar API dot, which glows green when the API is reachable.
pub fn api_dot<'a>(tokens: &'a Tokens, connected: bool) -> El<'a> {
    let color = if connected {
        tokens.accent
    } else {
        tokens.palette.danger
    };
    crate::widgets::circle(3.0, color)
}
