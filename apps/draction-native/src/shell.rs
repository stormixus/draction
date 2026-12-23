//! The main window shell: sidebar, body, drop highlight, modal and toasts.

mod sidebar;

use iced::widget::{Space, column, container, mouse_area, row, stack, text};
use iced::{Alignment, Fill};

use crate::app::{App, ConfirmAction, Message};
use crate::i18n::tr;
use crate::theme::{Tokens, spacing, type_scale};
use crate::views;
use crate::widgets::{El, buttons, dialog::Dialog, scroll};
use crate::widgets::nav_item::Pane;

/// Render the whole window for `state`.
pub fn view<'a>(state: &'a App, tokens: &'a Tokens) -> El<'a> {
    let locale = state.locale();

    let shell: El<'a> = if let Some(error) = &state.boot_error {
        boot_error(tokens, error)
    } else if state.settings.is_none() {
        // `!baseUrl || !initialized || !settings` in the React app.
        centered(tokens, tr(locale, "Initializing…"))
    } else {
        // The Draky and About hero cards show the animated preview; compute the
        // pose once (the static key frame under `reduce_motion`).
        let reduce_motion = state
            .settings
            .as_ref()
            .is_some_and(|s| s.reduce_motion);
        let draky_pose = state.draky_preview.display_pose(reduce_motion);

        let body: El<'_> = match state.pane {
            Pane::Runs => views::runs::view(
                tokens,
                views::runs::RunsView {
                    runs: &state.runs,
                    filter: state.filter,
                    counts: state.runs_counts,
                    total: state.runs_total(),
                    loading: state.runs_loading,
                    loading_more: state.runs_loading_more,
                    error: state.runs_error.as_deref(),
                    retrying: state.retrying.as_deref(),
                    locale,
                    now: state.now,
                },
            ),
            Pane::Rules => views::rules::view(
                tokens,
                views::rules::RulesView {
                    rules: &state.rules,
                    loading: state.rules_loading,
                    error: state.rules_error.as_deref(),
                    toggling: state.toggling.as_ref(),
                    locale,
                },
            ),
            Pane::General => match state.settings.as_ref() {
                Some(settings) => views::settings::general::view(
                    tokens,
                    views::settings::general::GeneralView { settings, locale },
                ),
                // Unreachable in practice: the shell only renders once the
                // settings have loaded.
                None => settings_placeholder(tokens, locale, Pane::General),
            },
            Pane::Inbox => match state.settings.as_ref() {
                Some(settings) => views::settings::inbox::view(
                    tokens,
                    views::settings::inbox::InboxView { settings, locale },
                ),
                None => settings_placeholder(tokens, locale, Pane::Inbox),
            },
            Pane::RulesBehavior => match state.settings.as_ref() {
                Some(settings) => views::settings::rules_behavior::view(
                    tokens,
                    views::settings::rules_behavior::RulesBehaviorView { settings, locale },
                ),
                None => settings_placeholder(tokens, locale, Pane::RulesBehavior),
            },
            Pane::Draky => match state.settings.as_ref() {
                Some(settings) => views::settings::draky::view(
                    tokens,
                    views::settings::draky::DrakyView {
                        settings,
                        locale,
                        pose: draky_pose,
                        animation_style: state.ui_state.animation_style,
                        lottie_frame: state.draky_preview.frame(),
                    },
                ),
                None => settings_placeholder(tokens, locale, Pane::Draky),
            },
            Pane::Safety => match state.settings.as_ref() {
                Some(settings) => views::settings::safety::view(
                    tokens,
                    views::settings::safety::SafetyView {
                        settings,
                        locale,
                        scope_draft: &state.scope_draft,
                    },
                ),
                None => settings_placeholder(tokens, locale, Pane::Safety),
            },
            Pane::Connections => match state.settings.as_ref() {
                Some(settings) => views::settings::connections::view(
                    tokens,
                    views::settings::connections::ConnectionsView {
                        settings,
                        locale,
                        api_port: state
                            .runtime
                            .as_ref()
                            .map(|r| r.api_port)
                            .unwrap_or(settings.api_port),
                        token: state.token.as_deref(),
                    },
                ),
                None => settings_placeholder(tokens, locale, Pane::Connections),
            },
            Pane::Advanced => match state.settings.as_ref() {
                Some(settings) => views::settings::advanced::view(
                    tokens,
                    views::settings::advanced::AdvancedView { settings, locale },
                ),
                None => settings_placeholder(tokens, locale, Pane::Advanced),
            },
            Pane::About => views::settings::about::view(
                tokens,
                views::settings::about::AboutView {
                    locale,
                    pose: draky_pose,
                    lottie_frame: state.draky_preview.frame(),
                    update: &state.update_status,
                },
            ),
        };

        // Sidebar on the left, body on the right: a `column` here would stack
        // them and split the window height between the two.
        let content = row![sidebar::sidebar(state, tokens), body_column(tokens, body)]
            .spacing(0.0)
            .width(Fill)
            .height(Fill);

        // The drop highlight and the modal stack on top of the shell.
        let shell_content: El<'_> = content.into();
        let mut layers = vec![with_drop_highlight(state, tokens, shell_content)];

        if let Some(run) = state.selected_run_detail() {
            let retrying = state
                .retrying
                .as_deref()
                .is_some_and(|id| id == run.summary.id);
            let date_format = state
                .settings
                .as_ref()
                .map(|s| s.date_format.as_str())
                .unwrap_or("YYYY-MM-DD");
            layers.push(views::run_detail::view(
                tokens,
                run,
                locale,
                retrying,
                date_format,
            ));
        }

        // The confirm dialog sits above the panes and below the toasts.
        if let Some(action) = state.confirm {
            layers.push(confirm_dialog(tokens, locale, action));
        }

        // The confirm-before-run modal (step 7-2): the front of the queue,
        // above the other dialogs and below the toasts.
        if let Some(front) = state.pending_confirmations.first() {
            layers.push(views::confirm_run::view(tokens, locale, front));
        }

        if let Some(toasts) = crate::widgets::toast::toast_stack(tokens, &state.toasts, locale) {
            layers.push(toasts);
        }

        if layers.len() == 1 {
            layers.pop().unwrap()
        } else {
            iced::widget::Stack::with_children(layers)
                .width(Fill)
                .height(Fill)
                .into()
        }
    };

    shell
}

/// The main body area: `flex-1 overflow-auto p-6`.
fn body_column<'a>(tokens: &'a Tokens, body: El<'a>) -> El<'a> {
    container(
        scroll::scrollable(tokens, container(body).padding(spacing::XL)).width(Fill),
    )
    .width(Fill)
    .height(Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(tokens.palette.bg)),
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// Wrap the shell in a full-window highlight while files hover over it.
fn with_drop_highlight<'a>(state: &App, tokens: &'a Tokens, content: El<'a>) -> El<'a> {
    if !state.drop_hovering {
        return content;
    }

    // The React overlay draws a translucent accent wash; the iced version paints
    // the same wash behind a transparent mouse area so the shell stays visible.
    let wash = tokens.accent.scale_alpha(0.12);
    stack![
        content,
        mouse_area(
            container(Space::new().width(Fill).height(Fill))
                .width(Fill)
                .height(Fill)
                .style(move |_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(wash)),
                    ..iced::widget::container::Style::default()
                })
        )
        .interaction(iced::mouse::Interaction::Grab)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Centered single-line message.
fn centered<'a>(tokens: &Tokens, message: String) -> El<'a> {
    container(
        text(message)
            .size(type_scale::SM)
            .color(tokens.palette.text_subtle),
    )
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .center_y(Fill)
    .into()
}

/// The startup failure, shown in place of the shell.
fn boot_error<'a>(tokens: &Tokens, error: &str) -> El<'a> {
    container(
        column![
            text("Draction")
                .size(type_scale::XL)
                .color(tokens.palette.text),
            text(error.to_string())
                .size(type_scale::SM)
                .color(tokens.palette.danger)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(spacing::MD)
        .width(Fill),
    )
    .padding(spacing::XL)
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .center_y(Fill)
    .into()
}

/// A settings pane, which arrives in a later step.
fn settings_placeholder<'a>(
    tokens: &'a Tokens,
    locale: crate::i18n::Locale,
    pane: Pane,
) -> El<'a> {
    let title = tr(locale, pane.label());
    let note = tr(locale, "Coming in next step");

    container(
        column![
            text(title)
                .size(type_scale::XL)
                .color(tokens.palette.text),
            text(note)
                .size(type_scale::SM)
                .color(tokens.palette.text_subtle),
        ]
        .spacing(spacing::SM)
        .width(Fill),
    )
    .width(Fill)
    .into()
}

/// The confirm dialog for a destructive Advanced-pane action.
///
/// The React app uses `window.confirm`; the backdrop and the close button
/// cancel too, through `CloseDialog`. Both buttons sit right-aligned with
/// Cancel first, and the confirm label drops the ellipsis the trigger
/// carries. iced 0.14 buttons are not keyboard-focusable, so no key press
/// (Enter included) can reach the destructive button; Escape closes.
fn confirm_dialog<'a>(
    tokens: &'a Tokens,
    locale: crate::i18n::Locale,
    action: ConfirmAction,
) -> El<'a> {
    let (question, confirm_label) = match action {
        ConfirmAction::ClearDatabase => (
            tr(locale, "Clear all events, runs and undo history?"),
            tr(locale, "Clear"),
        ),
        ConfirmAction::EraseRuntime => (
            tr(
                locale,
                "Erase settings, rules, workflows and runtime folders? This cannot be undone.",
            ),
            tr(locale, "Erase"),
        ),
    };

    let buttons = row![
        Space::new().width(Fill),
        buttons::button_widget(
            tokens,
            tr(locale, "Cancel"),
            buttons::Variant::Ghost,
            Some(Message::ConfirmCancel),
        ),
        buttons::button_widget(
            tokens,
            confirm_label,
            buttons::Variant::Danger,
            Some(Message::ConfirmProceed),
        ),
    ]
    .spacing(spacing::SM)
    .align_y(Alignment::Center)
    .width(Fill);

    Dialog::new(tokens, question)
        .close_label(tr(locale, "Close"))
        .push(buttons.into())
        .into_element()
}

#[cfg(test)]
mod tests {
    use draction_domain::settings::Settings;

    use super::*;
    use crate::app::App;
    use crate::i18n::Locale;

    /// A shell state with settings loaded and the given pane selected.
    fn shell_state(pane: Pane, lang: &str) -> App {
        let mut state = App {
            pane,
            settings: Some(Settings {
                language: lang.to_string(),
                ..Settings::default()
            }),
            ..App::default()
        };
        state.refresh_tokens();
        state
    }

    /// Every pane of the shell builds its widget tree in both locales.
    ///
    /// Building an `Element` needs no renderer, so this catches view-time
    /// panics in the shell assembly (sidebar, body, overlays) without booting
    /// iced.
    #[test]
    fn the_shell_builds_for_every_pane_in_both_locales() {
        for (lang, locale) in [("en", Locale::En), ("ko", Locale::Ko)] {
            for pane in [
                Pane::Runs,
                Pane::Rules,
                Pane::General,
                Pane::Inbox,
                Pane::RulesBehavior,
                Pane::Draky,
                Pane::Connections,
                Pane::Safety,
                Pane::Advanced,
                Pane::About,
            ] {
                let state = shell_state(pane, lang);
                assert_eq!(state.locale(), locale);
                let _: El = super::view(&state, state.tokens());
            }
        }
    }

    /// The two pre-settings states build too: the splash and the boot error.
    #[test]
    fn the_shell_builds_before_settings_and_on_boot_error() {
        let state = App::default();
        let _: El = super::view(&state, state.tokens());

        let state = App {
            boot_error: Some("boom".to_string()),
            ..App::default()
        };
        let _: El = super::view(&state, state.tokens());
    }
}
