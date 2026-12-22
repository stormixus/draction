//! Draky's phrases: the per-personality, per-locale voice lines the overlay
//! shows as the file-reaction bubble and the outcome toast.
//!
//! The step-4 spec: `draky_personality` changes the phrases — friendly is the
//! React copy, professional is neutral, silent says nothing. Every phrase
//! exists in English and Korean.
//!
//! These live here rather than in the shared `i18n` table because they are
//! Draky-specific content (personality-keyed, with interpolation), not the
//! React-parity UI strings that table mirrors.

use crate::i18n::Locale;
use crate::overlay::anim::FileKind;
use crate::overlay::behavior::Personality;

/// The moment a phrase is for.
///
/// There is no wave/greeting variant: React defines a wave phrase but never
/// shows it (the launch wave is animation-only), so porting it would be dead
/// code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhraseContext {
    /// The file-type reaction shown while eating; `None` when the file has no
    /// extension and React would show nothing.
    Reaction(Option<FileKind>),
    /// The success toast.
    Success {
        /// How many files were ingested.
        files: usize,
    },
    /// The failure toast.
    Failed {
        /// The error message, if there is one.
        message: Option<String>,
    },
    /// The too-large toast.
    TooBig,
}

/// The "Open Draction" link label on error toasts.
pub fn open_draction(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "Open Draction",
        Locale::Ko => "Draction 열기",
    }
}

/// The phrase for `context` under `personality`, or `None` when the personality
/// is silent (or the context has no line, e.g. a file with no extension).
pub fn phrase(personality: Personality, locale: Locale, context: PhraseContext) -> Option<String> {
    match personality {
        Personality::Silent => None,
        Personality::Friendly => friendly(locale, context),
        Personality::Professional => professional(locale, context),
    }
}

fn friendly(locale: Locale, context: PhraseContext) -> Option<String> {
    let ko = matches!(locale, Locale::Ko);
    let line = match context {
        PhraseContext::Reaction(kind) => match kind? {
            FileKind::Folder => pick(ko, "A whole bag!", "한가득이네!"),
            FileKind::Pdf => pick(ko, "Mmm, paperwork.", "음, 서류구나."),
            FileKind::Doc => pick(ko, "Crunchy.", "아삭아삭."),
            FileKind::Ppt => pick(ko, "So many slides...", "슬라이드가 많구만..."),
            FileKind::Other => pick(ko, "What is this?", "이건 뭐지?"),
        },
        PhraseContext::Success { files: 1 } => {
            pick(ko, "Yum! Tucked into Inbox.", "냠! Inbox에 넣어뒀어.")
        }
        PhraseContext::Success { files } => {
            pick(ko, &format!("Yum! {files} files sorted."), &format!("냠! 파일 {files}개 정리했어."))
        }
        PhraseContext::Failed { message: Some(message) } => {
            pick(ko, &format!("Oops — couldn't finish. {message}"), &format!("이런 — 끝내지 못했어. {message}"))
        }
        PhraseContext::Failed { message: None } => {
            pick(ko, "Oops — couldn't finish. Open log?", "이런 — 끝내지 못했어. 로그를 열까?")
        }
        PhraseContext::TooBig => pick(ko, "Oof, big one.", "우웁, 너무 커."),
    };
    Some(line)
}

fn professional(locale: Locale, context: PhraseContext) -> Option<String> {
    let ko = matches!(locale, Locale::Ko);
    let line = match context {
        PhraseContext::Reaction(kind) => match kind? {
            FileKind::Folder => pick(ko, "Folder received.", "폴더를 받았습니다."),
            FileKind::Pdf => pick(ko, "PDF received.", "PDF를 받았습니다."),
            FileKind::Doc => pick(ko, "Document received.", "문서를 받았습니다."),
            FileKind::Ppt => pick(ko, "Presentation received.", "발표 자료를 받았습니다."),
            FileKind::Other => pick(ko, "File received.", "파일을 받았습니다."),
        },
        PhraseContext::Success { files: 1 } => {
            pick(ko, "1 file moved to the Inbox.", "파일을 1개 받은 파일함으로 옮겼습니다.")
        }
        PhraseContext::Success { files } => pick(
            ko,
            &format!("{files} files moved to the Inbox."),
            &format!("파일을 {files}개 받은 파일함으로 옮겼습니다."),
        ),
        PhraseContext::Failed { message: Some(message) } => {
            pick(ko, &format!("Ingest failed. {message}"), &format!("정리에 실패했습니다. {message}"))
        }
        PhraseContext::Failed { message: None } => pick(ko, "Ingest failed.", "정리에 실패했습니다."),
        PhraseContext::TooBig => pick(ko, "The file exceeds the size limit.", "파일이 크기 제한을 초과했습니다."),
    };
    Some(line)
}

fn pick(ko: bool, english: &str, korean: &str) -> String {
    if ko {
        korean.to_string()
    } else {
        english.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Silent says nothing, in every context.
    #[test]
    fn silent_has_no_phrases() {
        for context in [
            PhraseContext::Reaction(Some(FileKind::Pdf)),
            PhraseContext::Success { files: 1 },
            PhraseContext::Failed { message: None },
            PhraseContext::TooBig,
        ] {
            assert_eq!(phrase(Personality::Silent, Locale::En, context.clone()), None);
            assert_eq!(phrase(Personality::Silent, Locale::Ko, context), None);
        }
    }

    /// Friendly reproduces the React copy in English.
    #[test]
    fn friendly_matches_the_react_phrases() {
        assert_eq!(
            phrase(Personality::Friendly, Locale::En, PhraseContext::Success { files: 1 }).as_deref(),
            Some("Yum! Tucked into Inbox.")
        );
        assert_eq!(
            phrase(Personality::Friendly, Locale::En, PhraseContext::Success { files: 3 }).as_deref(),
            Some("Yum! 3 files sorted.")
        );
        assert_eq!(
            phrase(Personality::Friendly, Locale::En, PhraseContext::TooBig).as_deref(),
            Some("Oof, big one.")
        );
        assert_eq!(
            phrase(
                Personality::Friendly,
                Locale::En,
                PhraseContext::Reaction(Some(FileKind::Pdf))
            )
            .as_deref(),
            Some("Mmm, paperwork.")
        );
    }

    /// A file with no extension gets no reaction, in either personality.
    #[test]
    fn no_extension_has_no_reaction() {
        assert_eq!(
            phrase(Personality::Friendly, Locale::En, PhraseContext::Reaction(None)),
            None
        );
        assert_eq!(
            phrase(Personality::Professional, Locale::Ko, PhraseContext::Reaction(None)),
            None
        );
    }

    /// Every phrase exists in Korean too (the table is not English-only).
    #[test]
    fn korean_phrases_are_present() {
        assert_eq!(
            phrase(Personality::Friendly, Locale::Ko, PhraseContext::TooBig).as_deref(),
            Some("우웁, 너무 커.")
        );
        assert!(phrase(Personality::Professional, Locale::Ko, PhraseContext::TooBig).is_some());
        assert_eq!(open_draction(Locale::Ko), "Draction 열기");
    }
}
