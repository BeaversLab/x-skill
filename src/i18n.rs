use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

const LANG_EN: u8 = 0;
const LANG_ZH: u8 = 1;

static EN: OnceLock<HashMap<String, String>> = OnceLock::new();
static ZH: OnceLock<HashMap<String, String>> = OnceLock::new();
static CURRENT_LANG: AtomicU8 = AtomicU8::new(LANG_EN);

const EN_YAML: &str = include_str!("../locales/en.yaml");
const ZH_YAML: &str = include_str!("../locales/zh.yaml");

fn en_map() -> &'static HashMap<String, String> {
    EN.get_or_init(|| serde_yml::from_str(EN_YAML).unwrap_or_default())
}

fn zh_map() -> &'static HashMap<String, String> {
    ZH.get_or_init(|| serde_yml::from_str(ZH_YAML).unwrap_or_default())
}

pub fn set_lang(lang: &str) {
    let code = if lang.eq_ignore_ascii_case("zh") {
        LANG_ZH
    } else {
        LANG_EN
    };
    CURRENT_LANG.store(code, Ordering::Relaxed);
}

pub fn lang() -> &'static str {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        LANG_ZH => "zh",
        _ => "en",
    }
}

pub fn is_zh() -> bool {
    CURRENT_LANG.load(Ordering::Relaxed) == LANG_ZH
}

/// Look up a translation key, falling back to English then the raw key (no memory leak).
pub fn get<'a>(key: &'a str) -> Cow<'a, str> {
    let map = if is_zh() { zh_map() } else { en_map() };
    if let Some(val) = map.get(key) {
        return Cow::Borrowed(val.as_str());
    }
    if let Some(val) = en_map().get(key) {
        return Cow::Borrowed(val.as_str());
    }
    Cow::Borrowed(key)
}

/// Look up a translation key and return an owned String.
///
/// - `t!("key")` — simple lookup
/// - `t!("key", "name" => value, "count" => 5)` — lookup with `{name}` placeholder replacement
#[macro_export]
macro_rules! t {
    ($key:expr) => {
        $crate::i18n::get($key).into_owned()
    };
    ($key:expr, $($name:expr => $val:expr),+ $(,)?) => {{
        let mut __s = $crate::i18n::get($key).into_owned();
        $(
            __s = __s.replace(
                &format!("{{{}}}", $name),
                &format!("{}", $val),
            );
        )+
        __s
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dynamic_language_switch() {
        set_lang("en");
        assert_eq!(lang(), "en");
        let en_val = t!("done");

        set_lang("zh");
        assert_eq!(lang(), "zh");
        let zh_val = t!("done");

        assert_ne!(en_val, zh_val);
        set_lang("en");
    }

    #[test]
    fn test_missing_key_falls_back_to_key() {
        assert_eq!(get("__nonexistent_key__"), "__nonexistent_key__");
    }

    #[test]
    fn test_en_and_zh_locale_keys_match() {
        let en = en_map();
        let zh = zh_map();
        assert!(!en.is_empty());
        for k in en.keys() {
            assert!(zh.contains_key(k), "missing key '{k}' in locales/zh.yaml");
        }
        for k in zh.keys() {
            assert!(en.contains_key(k), "extra key '{k}' in locales/zh.yaml");
        }
    }
}
