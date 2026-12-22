//! The Safety settings pane — ported from
//! `components/settings/panes/SafetyPane.tsx`.

use draction_domain::settings::Settings;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Color, Fill};

use crate::app::{Message, SettingsField};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, mono_font, spacing, type_scale};
use crate::widgets::{El, buttons, settings, switch};

/// The display state of the Safety pane.
pub struct SafetyView<'a> {
    /// The current settings.
    pub settings: &'a Settings,
    /// Locale for labels.
    pub locale: Locale,
    /// The draft path in the add row, the React `newScope` state.
    pub scope_draft: &'a str,
}

/// The dangerous nodes, in sidebar order: key, label, color.
///
/// `exec` and `ssh` carry `text-warning`; `delete` carries `text-danger`.
const DANGEROUS_NODES: [(&str, &str, u32); 3] = [
    ("exec", "run shell commands", 0xfbbf24),
    ("ssh", "remote shell", 0xfbbf24),
    ("delete", "permanently remove files", 0xf87171),
];

/// The confirmations, in sidebar order: key, label.
const CONFIRMATIONS: [(&str, &str); 2] = [
    ("system_folders", "Confirm rules that touch system folders"),
    ("batch_ingest", "Confirm batch ingests over 100 files"),
];

/// Render the Safety pane.
pub fn view<'a>(tokens: &'a Tokens, state: SafetyView<'a>) -> El<'a> {
    let locale = state.locale;
    let settings = state.settings;

    column![
        settings::pane_header(
            tokens,
            tr(locale, "Safety"),
            Some(tr(
                locale,
                "Limits and confirmations that protect you from oopsies.",
            )),
        ),
        path_scopes(tokens, state),
        dangerous_nodes(tokens, locale, settings),
        confirmations(tokens, locale, settings),
    ]
    .spacing(0.0)
    .width(Fill)
    .into()
}

/// The Path scopes section: one row per scope plus the add row.
fn path_scopes<'a>(tokens: &'a Tokens, state: SafetyView<'a>) -> El<'a> {
    let locale = state.locale;
    let paths = &state.settings.allowed_path_scopes;

    let mut body = column![].spacing(0.0).width(Fill);

    for (index, path) in paths.iter().enumerate() {
        // The React row removes by index, so the next list is built the same way.
        let next: Vec<String> = paths
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, path)| path.clone())
            .collect();

        // The mono path, then the "Not active yet" chip: the scope list is
        // stored but no engine code enforces it.
        let label: El<'a> = super::label_with_chip(
            tokens,
            locale,
            "allowed_path_scopes",
            text(path.clone())
                .size(type_scale::SM)
                .font(mono_font())
                .color(tokens.palette.text)
                .into(),
        );

        body = body.push(settings::row_with_label(
            tokens,
            label,
            Some(tr(locale, "Allowed scope")),
            index + 1 == paths.len(),
            buttons::button_widget(
                tokens,
                tr(locale, "Remove"),
                buttons::Variant::Ghost,
                Some(Message::SettingChanged(SettingsField::AllowedPathScopes(
                    next,
                ))),
            ),
        ));
    }

    // `border-t border-border p-3` with `flex items-center gap-2` inside.
    let add = container(
        row![
            settings::text_input(
                tokens,
                state.scope_draft,
                220.0,
                Message::AddScope,
                Message::ScopeDraftChanged,
            ),
            buttons::button_widget(
                tokens,
                tr(locale, "Add"),
                buttons::Variant::Primary,
                Some(Message::AddScope),
            ),
        ]
        .spacing(spacing::SM)
        .align_y(Alignment::Center)
        .width(Fill),
    )
    .padding(12.0)
    .width(Fill);

    body = body
        .push(crate::widgets::divider(tokens))
        .push(add);

    settings::section(
        tokens,
        tr(locale, "Path scopes"),
        // Reading is not limited, only writing and moving; the Inbox is always
        // allowed (step 7-3). The old React hint said "read or write".
        Some(tr(
            locale,
            "Workflows can only write or move files inside these folders. The Inbox is always allowed.",
        )),
        body.into(),
    )
}

/// The Dangerous nodes section.
fn dangerous_nodes<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    settings: &Settings,
) -> El<'a> {
    let nodes = &settings.allowed_dangerous_nodes;

    let mut body = column![].spacing(0.0).width(Fill);
    for (index, (key, label, color)) in DANGEROUS_NODES.iter().enumerate() {
        let label = super::label_with_chip(
            tokens,
            locale,
            "allowed_dangerous_nodes",
            node_label(tokens, locale, key, crate::theme::hex(*color), label),
        );
        body = body.push(array_switch_row(
            tokens,
            label,
            nodes.iter().any(|node| node == key),
            key,
            dangerous_node,
            index + 1 == DANGEROUS_NODES.len(),
        ));
    }

    settings::section(
        tokens,
        tr(locale, "Dangerous nodes"),
        // Honest about this version: the gate blocks these nodes, and even an
        // allowed one has no executor yet (step 7-1). The old React hint
        // ("each one needs a second confirmation") described a confirmation
        // that was never implemented.
        Some(tr(
            locale,
            "Disabled by default. This version blocks these nodes and cannot run them even when allowed.",
        )),
        body.into(),
    )
}

/// The Confirmations section.
fn confirmations<'a>(tokens: &'a Tokens, locale: Locale, settings: &Settings) -> El<'a> {
    let entries = &settings.require_confirmation_for;

    let mut body = column![].spacing(0.0).width(Fill);
    for (index, (key, label)) in CONFIRMATIONS.iter().enumerate() {
        let label = super::label_with_chip(
            tokens,
            locale,
            "require_confirmation_for",
            text(tr(locale, label))
                .size(type_scale::MD)
                .color(tokens.palette.text)
                .into(),
        );

        body = body.push(array_switch_row(
            tokens,
            label,
            entries.iter().any(|entry| entry == key),
            key,
            confirmation,
            index + 1 == CONFIRMATIONS.len(),
        ));
    }

    settings::section(tokens, tr(locale, "Confirmations"), None, body.into())
}

/// A row whose switch toggles one entry of a settings array.
///
/// `label` is the caller-built label — wrap it in [`super::label_with_chip`]
/// so the "Not active yet" chip appears.
fn array_switch_row<'a>(
    tokens: &'a Tokens,
    label: El<'a>,
    checked: bool,
    key: &'static str,
    make: fn(String, bool) -> SettingsField,
    last: bool,
) -> El<'a> {
    settings::row_with_label(
        tokens,
        label,
        None,
        last,
        switch::switch(
            tokens,
            checked,
            Some(Message::SettingChanged(make(key.to_string(), !checked))),
        ),
    )
}

/// A dangerous-node label: the mono node name in its warning or danger color,
/// then ` · ` and the translated description.
fn node_label<'a>(
    tokens: &'a Tokens,
    locale: Locale,
    node: &'static str,
    color: Color,
    description: &'static str,
) -> El<'a> {
    row![
        text(node)
            .size(type_scale::SM)
            .font(mono_font())
            .color(color),
        text(format!(" · {}", tr(locale, description)))
            .size(type_scale::MD)
            .color(tokens.palette.text),
    ]
    .spacing(0.0)
    .align_y(Alignment::Center)
    .into()
}

/// [`SettingsField::DangerousNode`] as a function pointer.
fn dangerous_node(key: String, enabled: bool) -> SettingsField {
    SettingsField::DangerousNode { key, enabled }
}

/// [`SettingsField::Confirmation`] as a function pointer.
fn confirmation(key: String, enabled: bool) -> SettingsField {
    SettingsField::Confirmation { key, enabled }
}