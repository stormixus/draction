//! The localized reason for a safety- or confirmation-blocked run (step 7-2).
//!
//! The run detail and the toast both show a reason built from the error
//! `code`/`kind`/`subject`, never the raw JSON or an English message in a
//! Korean UI. An ordinary `WORKFLOW_ERROR` keeps its message (the run detail's
//! existing behaviour); this module only covers the safety/confirmation codes.

use crate::i18n::{Locale, tr};

/// The error codes the safety gate and the confirmation write on a failed run.
pub const SAFETY_BLOCKED: &str = "SAFETY_BLOCKED";
pub const CONFIRMATION_DECLINED: &str = "CONFIRMATION_DECLINED";
pub const CONFIRMATION_UNAVAILABLE: &str = "CONFIRMATION_UNAVAILABLE";

/// Whether the error `code` is a safety/confirmation block (vs an ordinary
/// workflow error), so the UI shows a localized reason and not the raw message.
pub fn is_safety_code(code: Option<&str>) -> bool {
    matches!(
        code,
        Some(SAFETY_BLOCKED) | Some(CONFIRMATION_DECLINED) | Some(CONFIRMATION_UNAVAILABLE)
    )
}

/// The localized reason for a safety/confirmation-blocked run, built from
/// `code`/`kind`/`subject`. Returns `None` when the code is not one of the
/// safety/confirmation codes (the caller then shows the raw message).
pub fn localized_reason(
    locale: Locale,
    code: Option<&str>,
    kind: Option<&str>,
    subject: Option<&str>,
) -> Option<String> {
    let subject = subject.unwrap_or("");
    let replace = |text: String| text.replace("{subject}", subject);

    match code? {
        SAFETY_BLOCKED => match kind? {
            "path_scope" => Some(replace(tr(
                locale,
                "A rule would write to {subject}, outside the allowed folders. Add it in Settings > Safety.",
            ))),
            "dangerous_node" => Some(replace(tr(
                locale,
                "The '{subject}' node is dangerous and is not allowed. Enable it in Settings > Safety.",
            ))),
            "unsupported_node" => Some(replace(tr(
                locale,
                "The '{subject}' node is allowed, but this version cannot run it yet.",
            ))),
            _ => None,
        },
        CONFIRMATION_DECLINED => Some(replace(tr(
            locale,
            "The confirmation was declined: the rule would have written to {subject}.",
        ))),
        CONFIRMATION_UNAVAILABLE => Some(replace(tr(
            locale,
            "The rule would write to {subject}, a system folder, but this client cannot ask. Turn off 'system_folders' in Settings > Safety.",
        ))),
        _ => None,
    }
}

/// Whether a run detail should offer the "Open Safety settings" button: the
/// block is a path-scope one, whose fix lives in the Safety pane.
pub fn opens_safety_settings(code: Option<&str>, kind: Option<&str>) -> bool {
    code == Some(SAFETY_BLOCKED) && kind == Some("path_scope")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_safety_codes_are_recognized() {
        assert!(is_safety_code(Some(SAFETY_BLOCKED)));
        assert!(is_safety_code(Some(CONFIRMATION_DECLINED)));
        assert!(is_safety_code(Some(CONFIRMATION_UNAVAILABLE)));
        assert!(!is_safety_code(Some("WORKFLOW_ERROR")));
        assert!(!is_safety_code(None));
    }

    /// The Korean reason is Korean and carries the subject, not the English
    /// message or the raw JSON.
    #[test]
    fn the_korean_reason_is_localized_and_carries_the_subject() {
        let reason = localized_reason(
            Locale::Ko,
            Some(SAFETY_BLOCKED),
            Some("path_scope"),
            Some("/tmp/x"),
        )
        .expect("a path_scope block has a reason");
        assert!(reason.contains("/tmp/x"), "the subject is interpolated");
        assert!(reason.contains("안전"), "the reason is Korean");
        assert!(!reason.contains("Settings > Safety"), "no English in Korean");
    }

    #[test]
    fn the_english_reason_carries_the_subject() {
        let reason = localized_reason(
            Locale::En,
            Some(CONFIRMATION_DECLINED),
            Some("system_folders"),
            Some("/usr"),
        )
        .expect("a declined confirmation has a reason");
        assert!(reason.contains("/usr"));
    }

    #[test]
    fn an_ordinary_error_has_no_localized_reason() {
        assert!(localized_reason(Locale::Ko, Some("WORKFLOW_ERROR"), None, None).is_none());
        assert!(localized_reason(Locale::Ko, None, None, None).is_none());
    }

    #[test]
    fn only_a_path_scope_block_opens_the_safety_settings() {
        assert!(opens_safety_settings(Some(SAFETY_BLOCKED), Some("path_scope")));
        assert!(!opens_safety_settings(Some(SAFETY_BLOCKED), Some("dangerous_node")));
        assert!(!opens_safety_settings(Some(CONFIRMATION_DECLINED), Some("system_folders")));
    }
}
