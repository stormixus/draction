//! The snapshot-mode contact sheet: every Draky state's sampled poses,
//! rendered by the real overlay view code on a mid-grey background, so the
//! animation can be reviewed from one image (`overlay-poses.png`).
//!
//! Snapshot mode opens a window sized to [`window_size`], renders this sheet
//! in it and screenshots it. The poses come from [`crate::overlay::poses`]
//! (the animation engine sampled on the 30 fps grid) and each cell draws
//! through [`crate::overlay::view::pose_cell`], the overlay window's own
//! sprite rendering.

use iced::widget::{column, container, row, text};
use iced::{Alignment, Color, Element, Size};

use crate::app::Message;
use crate::overlay::poses;
use crate::overlay::view;

/// The pose cell size in logical pixels.
pub const CELL: f32 = 96.0;
/// The state-label column width.
pub const LABEL: f32 = 120.0;
/// The sheet's outer padding.
pub const PAD: f32 = 16.0;
/// The gap between cells and rows.
pub const GAP: f32 = 4.0;
/// The title row height.
pub const HEADER: f32 = 36.0;

/// The mid-grey background the poses are reviewed on.
const BACKGROUND: Color = Color::from_rgb(0.5, 0.5, 0.5);
/// The cell background, slightly darker than the sheet.
const CELL_BACKGROUND: Color = Color::from_rgb(0.42, 0.42, 0.42);
/// The cell border.
const BORDER: Color = Color::from_rgb(0.3, 0.3, 0.3);
/// The label and title colour.
const FOREGROUND: Color = Color::WHITE;

/// The window size that fits the sheet exactly.
pub fn window_size() -> Size {
    let n = poses::SAMPLES as f32;
    let rows = poses::STATES.len() as f32;
    Size::new(
        2.0 * PAD + LABEL + GAP + n * CELL + (n - 1.0) * GAP,
        2.0 * PAD + HEADER + GAP + rows * CELL + (rows - 1.0) * GAP,
    )
}

/// The contact sheet element.
pub fn view() -> Element<'static, Message> {
    let mut rows = column![].spacing(GAP);
    for (state, samples) in poses::samples() {
        let mut cells = row![].spacing(GAP);
        for pose in &samples {
            cells = cells.push(
                container(view::pose_cell(pose, CELL))
                    .width(CELL)
                    .height(CELL)
                    .style(|_| iced::widget::container::Style {
                        background: Some(iced::Background::Color(CELL_BACKGROUND)),
                        border: iced::Border {
                            color: BORDER,
                            width: 1.0,
                            radius: 6.0.into(),
                        },
                        ..iced::widget::container::Style::default()
                    }),
            );
        }
        rows = rows.push(
            row![
                container(text(poses::label(state)).size(14.0).color(FOREGROUND))
                    .width(LABEL)
                    .height(CELL),
                cells,
            ]
            .spacing(GAP)
            .align_y(Alignment::Center),
        );
    }

    container(
        column![
            text("Draky — 8 sampled poses per state")
                .size(16.0)
                .color(FOREGROUND)
                .height(HEADER),
            rows,
        ]
        .spacing(GAP),
    )
    .width(window_size().width)
    .height(window_size().height)
    .padding(PAD)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(BACKGROUND)),
        ..iced::widget::container::Style::default()
    })
    .into()
}