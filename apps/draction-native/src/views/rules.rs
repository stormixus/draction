//! The Rules pane — ported from `components/RulesPanel.tsx`.

use draction_app_core::RuleSummary;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Fill};

use crate::app::{Message, RuleToggle};
use crate::i18n::{Locale, tr};
use crate::theme::{Tokens, radii, spacing, type_scale};
use crate::widgets::{El, card, scroll, switch};

/// The display state of the rules pane.
///
/// Every field is a reference or `Copy`, so the struct is `Copy`.
#[derive(Clone, Copy)]
pub struct RulesView<'a> {
    /// Every rule, in `order_index` order.
    pub rules: &'a [RuleSummary],
    /// Whether the first load is still in flight.
    pub loading: bool,
    /// The last load error, if any.
    pub error: Option<&'a str>,
    /// Which rule is mid-toggle, if any.
    pub toggling: Option<&'a RuleToggle>,
    /// Locale for labels.
    pub locale: Locale,
}

/// Render the Rules pane.
pub fn view<'a>(tokens: &'a Tokens, state: RulesView<'a>) -> El<'a> {
    if state.loading && state.rules.is_empty() {
        return card::placeholder(
            tokens,
            text(tr(state.locale, "Loading rules…"))
                .size(type_scale::SM)
                .color(tokens.palette.text_subtle)
                .into(),
        );
    }

    let mut body = column![].spacing(spacing::SM).width(Fill);

    if let Some(error) = state.error {
        body = body.push(error_banner(tokens, state.locale, error));
    }

    if state.rules.is_empty() && state.error.is_none() {
        body = body.push(card::placeholder(
            tokens,
            text(tr(state.locale, "No rules configured."))
                .size(type_scale::SM)
                .color(tokens.palette.text_subtle)
                .into(),
        ));
    } else {
        for rule in state.rules {
            body = body.push(rule_row(tokens, state, rule));
        }
    }

    container(scroll::scrollable(tokens, body).width(Fill)).width(Fill).into()
}

/// One rule row: name, id, and the enable switch.
fn rule_row<'a>(tokens: &'a Tokens, state: RulesView<'a>, rule: &'a RuleSummary) -> El<'a> {
    let left = column![
        text(rule.name.clone())
            .size(type_scale::LG)
            .color(tokens.palette.text),
        text(rule.id.clone())
            .size(type_scale::SM)
            .font(crate::theme::mono_font())
            .color(tokens.palette.text_subtle),
    ]
    .spacing(2.0)
    .width(Fill);

    // The switch is inert while this rule's mutation is in flight.
    let pending = state.toggling.map(|t| t.rule_id.as_str()) == Some(rule.id.as_str());
    let on_toggle = if pending {
        None
    } else {
        Some(Message::ToggleRule {
            rule_id: rule.id.clone(),
            enabled: !rule.enabled,
        })
    };

    let content = row![
        container(left).width(Fill),
        switch::switch(tokens, rule.enabled, on_toggle),
    ]
    .spacing(spacing::LG)
    .align_y(Alignment::Center)
    .width(Fill);

    card::list_row(tokens, content.into())
}

/// The danger banner above the list.
fn error_banner<'a>(tokens: &'a Tokens, locale: Locale, error: &str) -> El<'a> {
    let content = row![
        text(tr(locale, "Failed to load rules:"))
            .size(type_scale::SM)
            .color(tokens.palette.danger),
        text(error.to_string())
            .size(type_scale::SM)
            .color(tokens.palette.danger),
    ]
    .spacing(radii::XS);

    card::banner(tokens, tokens.palette.danger, content.into())
}
