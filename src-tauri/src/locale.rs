use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        LazyLock,
    },
};

const LANGS: [&str; 4] = ["en", "ru", "ar", "zh-CN"];
static LANGUAGE: AtomicUsize = AtomicUsize::new(0);
type Messages = HashMap<String, HashMap<String, String>>;
static MESSAGES: LazyLock<Messages> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/lib/messages.json")).expect("invalid translations")
});

#[tauri::command]
pub fn set_language(lang: String) {
    LANGUAGE.store(
        LANGS.iter().position(|&s| s == lang).unwrap_or_default(),
        Ordering::Relaxed,
    );
}

pub fn tr(key: &'static str) -> &'static str {
    let lang = LANGS[LANGUAGE.load(Ordering::Relaxed)];
    MESSAGES
        .get(key)
        .and_then(|row| row.get(lang).or_else(|| row.get("en")))
        .map_or(key, String::as_str)
}

#[test]
fn translations_are_complete() {
    for (key, row) in MESSAGES.iter() {
        for lang in LANGS {
            assert!(
                row.get(lang).is_some_and(|s| !s.trim().is_empty()),
                "{key} / {lang}"
            );
        }
    }
}
