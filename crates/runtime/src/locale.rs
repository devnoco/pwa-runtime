//! Windows display language. Anything other than Korean is shown in English.

use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ko,
    En,
}

const LANG_KOREAN: u16 = 0x12;

pub fn current() -> Lang {
    static LANG: OnceLock<Lang> = OnceLock::new();
    *LANG.get_or_init(|| {
        if let Ok(value) = std::env::var("PWA_RUNTIME_LANG") {
            return if value.starts_with("ko") {
                Lang::Ko
            } else {
                Lang::En
            };
        }
        // SAFETY: a query function with no arguments.
        let langid = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        if langid & 0x3ff == LANG_KOREAN {
            Lang::Ko
        } else {
            Lang::En
        }
    })
}

pub fn is_korean() -> bool {
    current() == Lang::Ko
}

/// Picks the text for the current language.
pub fn pick(ko: &'static str, en: &'static str) -> &'static str {
    if is_korean() { ko } else { en }
}

/// Formatting version of `pick`: `say!(ko: "...{x}", en: "...{x}")`
#[macro_export]
macro_rules! say {
    (ko: $ko:literal, en: $en:literal $(,)?) => {
        if $crate::locale::is_korean() {
            format!($ko)
        } else {
            format!($en)
        }
    };
}
