//! Локализация интерфейса.
//!
//! Язык берётся из системного окружения, как в Folio: `LC_ALL`, затем
//! `LC_MESSAGES`, затем `LANG`. Значение `language` в config.toml может
//! явно задать `en` или `ru`; `auto` оставляет выбор системе.
//! Неизвестный язык откатывается на английский.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use serde_json::Value;

const EN_JSON: &str = include_str!("en.json");
const RU_JSON: &str = include_str!("ru.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    En,
    Ru,
}

impl Language {
    fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Ru => "ru",
        }
    }

    fn catalog(self) -> &'static str {
        match self {
            Language::En => EN_JSON,
            Language::Ru => RU_JSON,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    One,
    Few,
    Many,
    Other,
}

#[derive(Clone, Copy)]
enum Entry {
    Text(&'static str),
    Plural(Plural),
}

#[derive(Clone, Copy)]
struct Plural {
    one: Option<&'static str>,
    few: Option<&'static str>,
    many: Option<&'static str>,
    other: &'static str,
}

impl Plural {
    fn select(&self, category: Category) -> &'static str {
        match category {
            Category::One => self.one.unwrap_or(self.other),
            Category::Few => self.few.unwrap_or(self.other),
            Category::Many => self.many.unwrap_or(self.other),
            Category::Other => self.other,
        }
    }
}

impl Entry {
    fn select(&self, category: Category) -> &'static str {
        match self {
            Entry::Text(text) => text,
            Entry::Plural(plural) => plural.select(category),
        }
    }

    fn text(&self) -> &'static str {
        match self {
            Entry::Text(text) => text,
            Entry::Plural(plural) => plural.other,
        }
    }
}

struct Locale {
    language: Language,
    entries: HashMap<&'static str, Entry>,
}

static CURRENT: OnceLock<RwLock<Locale>> = OnceLock::new();
static EN_ENTRIES: OnceLock<HashMap<&'static str, Entry>> = OnceLock::new();

/// Загружает язык из config.toml. Вызывается один раз после config::load().
pub fn load() {
    let setting = crate::config::get().language;
    let locale = Locale::load(resolve(&setting));
    match CURRENT.get() {
        Some(current) => *current.write().unwrap() = locale,
        None => {
            let _ = CURRENT.set(RwLock::new(locale));
        }
    }
}

/// Переключает язык без перезапуска. `auto` снова смотрит на окружение.
pub fn set_language(code: &str) {
    let language = resolve(code);
    *current().write().unwrap() = Locale::load(language);
}

/// Код активного языка: `en` или `ru`.
pub fn current_language() -> &'static str {
    language().code()
}

/// Простая строка каталога. Отсутствующий ключ откатывается на английский.
pub fn t(key: &'static str) -> &'static str {
    {
        let guard = current().read().unwrap();
        if let Some(entry) = guard.entries.get(key) {
            return entry.text();
        }
    }
    en_entries().get(key).map(Entry::text).unwrap_or(key)
}

/// Строка с числом и русскими формами: `{n}` заменяется на `n`.
pub fn trn(key: &'static str, n: u64) -> String {
    let (category, template) = {
        let guard = current().read().unwrap();
        let category = category(guard.language, n);
        (
            category,
            guard.entries.get(key).map(|entry| entry.select(category)),
        )
    };
    let template = template.or_else(|| en_entries().get(key).map(|entry| entry.select(category)));

    let Some(template) = template else {
        return n.to_string();
    };

    template.replace("{n}", &n.to_string())
}

/// Строка с именованными плейсхолдерами вида `{name}`.
pub fn tf(key: &'static str, args: &[(&str, &str)]) -> String {
    let template = {
        let guard = current().read().unwrap();
        guard.entries.get(key).map(Entry::text)
    }
    .or_else(|| en_entries().get(key).map(Entry::text))
    .unwrap_or(key);

    let mut result = template.to_string();
    for (name, value) in args {
        result = result.replace(&format!("{{{name}}}"), value);
    }
    result
}

/// Количество треков с правильной формой слова.
pub fn track_count(n: usize) -> String {
    trn("track_count", n as u64)
}

fn current() -> &'static RwLock<Locale> {
    CURRENT.get_or_init(|| RwLock::new(Locale::load(resolve("auto"))))
}

fn language() -> Language {
    current().read().unwrap().language
}

fn en_entries() -> &'static HashMap<&'static str, Entry> {
    EN_ENTRIES.get_or_init(|| parse_catalog(EN_JSON))
}

impl Locale {
    fn load(language: Language) -> Self {
        Self {
            language,
            entries: parse_catalog(language.catalog()),
        }
    }
}

fn resolve(setting: &str) -> Language {
    let setting = setting.trim();
    if setting.is_empty() || setting.eq_ignore_ascii_case("auto") {
        return from_env().unwrap_or(Language::En);
    }

    language_from_code(setting).unwrap_or_else(|| {
        eprintln!("omatunes: unknown language '{setting}', using English");
        Language::En
    })
}

fn from_env() -> Option<Language> {
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        if value.trim().is_empty() {
            continue;
        }
        // Первое явное значение окружения главнее следующих переменных.
        return Some(language_from_code(&value).unwrap_or(Language::En));
    }
    None
}

fn language_from_code(raw: &str) -> Option<Language> {
    let base = raw.trim().split(['.', '@']).next().unwrap_or("");
    let primary = base
        .split(['_', '-'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    match primary.as_str() {
        "en" => Some(Language::En),
        "ru" => Some(Language::Ru),
        _ => None,
    }
}

fn category(language: Language, n: u64) -> Category {
    match language {
        Language::En => {
            if n == 1 {
                Category::One
            } else {
                Category::Other
            }
        }
        Language::Ru => {
            let n10 = n % 10;
            let n100 = n % 100;
            if n10 == 1 && n100 != 11 {
                Category::One
            } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
                Category::Few
            } else {
                Category::Many
            }
        }
    }
}

fn parse_catalog(source: &str) -> HashMap<&'static str, Entry> {
    let value: Value = serde_json::from_str(source).expect("omatunes: invalid locale catalog");
    let object = value
        .as_object()
        .expect("omatunes: locale catalog must be a JSON object");

    let mut entries = HashMap::with_capacity(object.len());
    for (key, value) in object {
        let entry = match value {
            Value::String(text) => Entry::Text(leak(text.clone())),
            Value::Object(plural) => {
                let other = plural
                    .get("other")
                    .and_then(Value::as_str)
                    .or_else(|| plural.get("one").and_then(Value::as_str))
                    .or_else(|| plural.get("many").and_then(Value::as_str))
                    .unwrap_or("");
                Entry::Plural(Plural {
                    one: plural_text(plural, "one"),
                    few: plural_text(plural, "few"),
                    many: plural_text(plural, "many"),
                    other: leak(other.to_string()),
                })
            }
            _ => continue,
        };
        entries.insert(leak(key.clone()), entry);
    }

    entries
}

fn plural_text(object: &serde_json::Map<String, Value>, key: &str) -> Option<&'static str> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(|text| leak(text.to_string()))
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCALE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn catalog_keys(source: &str) -> Vec<String> {
        let value: Value = serde_json::from_str(source).expect("valid catalog");
        let mut keys: Vec<String> = value
            .as_object()
            .expect("catalog object")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn catalogs_have_same_keys() {
        assert_eq!(catalog_keys(EN_JSON), catalog_keys(RU_JSON));
    }

    #[test]
    fn plural_entries_have_other_form() {
        for source in [EN_JSON, RU_JSON] {
            let value: Value = serde_json::from_str(source).expect("valid catalog");
            for (key, entry) in value.as_object().expect("catalog object") {
                if let Value::Object(forms) = entry {
                    assert!(
                        forms.get("other").and_then(Value::as_str).is_some(),
                        "{key}: plural entry needs \"other\""
                    );
                }
            }
        }
    }

    #[test]
    fn language_codes_are_normalized() {
        assert_eq!(language_from_code("ru_RU.UTF-8"), Some(Language::Ru));
        assert_eq!(language_from_code("ru-RU"), Some(Language::Ru));
        assert_eq!(language_from_code("en_US.UTF-8"), Some(Language::En));
        assert_eq!(language_from_code("C.UTF-8"), None);
        assert_eq!(language_from_code("POSIX"), None);
    }

    #[test]
    fn russian_plural_categories() {
        let cases = [
            (1, Category::One),
            (2, Category::Few),
            (5, Category::Many),
            (11, Category::Many),
            (21, Category::One),
            (22, Category::Few),
            (25, Category::Many),
            (101, Category::One),
            (111, Category::Many),
        ];

        for (n, expected) in cases {
            assert_eq!(category(Language::Ru, n), expected, "n = {n}");
        }
    }

    #[test]
    fn russian_catalog_selects_forms() {
        let locale = Locale::load(Language::Ru);
        let entry = locale.entries.get("track_count").expect("track_count key");

        assert_eq!(entry.select(Category::One), "{n} трек");
        assert_eq!(entry.select(Category::Few), "{n} трека");
        assert_eq!(entry.select(Category::Many), "{n} треков");
    }

    #[test]
    fn switching_language_updates_strings() {
        let _guard = TEST_LOCALE_LOCK.lock().unwrap();
        set_language("ru");
        assert_eq!(t("Unknown"), "Неизвестно");
        assert_eq!(track_count(2), "2 трека");

        set_language("en");
        assert_eq!(t("Unknown"), "Unknown");
        assert_eq!(track_count(2), "2 tracks");
    }

    #[test]
    fn auto_detects_system_russian() {
        let _guard = TEST_LOCALE_LOCK.lock().unwrap();
        let names = ["LC_ALL", "LC_MESSAGES", "LANG"];
        let saved: Vec<(&str, Option<std::ffi::OsString>)> = names
            .iter()
            .map(|name| (*name, std::env::var_os(name)))
            .collect();

        std::env::remove_var("LC_ALL");
        std::env::remove_var("LC_MESSAGES");
        std::env::set_var("LANG", "ru_RU.UTF-8");

        set_language("auto");
        assert_eq!(t("Unknown"), "Неизвестно");
        assert_eq!(current_language(), "ru");

        for (name, value) in saved {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        set_language("en");
    }
}
