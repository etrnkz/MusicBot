use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use dashmap::DashMap;
use musicbot_common::{BotError, LocalizationProvider};
use tracing::instrument;

pub struct I18nEngine {
    locales: Arc<DashMap<String, Locale>>,
    fallback_lang: String,
}

#[derive(Debug, Clone)]
struct Locale {
    #[allow(dead_code)]
    locale: String,
    translations: HashMap<String, String>,
}

fn flatten_toml(table: &toml::value::Table, prefix: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    for (key, value) in table {
        let full_key = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{}.{key}", prefix)
        };
        match value {
            toml::Value::Table(tbl) => {
                result.extend(flatten_toml(tbl, &full_key));
            }
            toml::Value::String(s) => {
                result.insert(full_key, s.clone());
            }
            _ => {
                result.insert(full_key, value.to_string());
            }
        }
    }
    result
}

impl I18nEngine {
    pub fn new() -> Self {
        let locales = Arc::new(DashMap::new());
        let engine = Self {
            locales,
            fallback_lang: "en".into(),
        };
        engine.load_builtin();
        engine
    }

    fn load_builtin(&self) {
        let en = locale_en();
        self.locales.insert("en".into(), en);
        let es = locale_es();
        self.locales.insert("es".into(), es);
        let fr = locale_fr();
        self.locales.insert("fr".into(), fr);
        let de = locale_de();
        self.locales.insert("de".into(), de);
        let pt = locale_pt();
        self.locales.insert("pt".into(), pt);
        let ru = locale_ru();
        self.locales.insert("ru".into(), ru);
        let ja = locale_ja();
        self.locales.insert("ja".into(), ja);
        let ko = locale_ko();
        self.locales.insert("ko".into(), ko);
        let zh = locale_zh();
        self.locales.insert("zh".into(), zh);
        let ar = locale_ar();
        self.locales.insert("ar".into(), ar);
        let hi = locale_hi();
        self.locales.insert("hi".into(), hi);
    }

    pub fn load_from_toml(&self, lang: &str, toml_content: &str) -> Result<(), BotError> {
        let table: toml::value::Table = toml::from_str(toml_content)
            .map_err(|e| BotError::Config(format!("Failed to parse locale {lang}: {e}")))?;
        let locale_val = table.get("locale").and_then(|v| v.as_str()).unwrap_or(lang);
        let mut translations = flatten_toml(&table, "");
        translations.remove("locale");
        let locale = Locale {
            locale: locale_val.to_string(),
            translations,
        };
        self.locales.insert(lang.to_string(), locale);
        Ok(())
    }
}

#[async_trait]
impl LocalizationProvider for I18nEngine {
    #[instrument(skip(self))]
    async fn translate(&self, key: &str, lang: &str) -> String {
        self.resolve(key, lang)
    }

    #[instrument(skip(self))]
    async fn translate_with_args(&self, key: &str, lang: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.resolve(key, lang);
        for (placeholder, value) in args {
            text = text.replace(&format!("{{{placeholder}}}"), value);
        }
        text
    }

    fn supported_languages(&self) -> Vec<&'static str> {
        vec!["en", "es", "fr", "de", "pt", "ru", "ja", "ko", "zh", "ar", "hi"]
    }

    fn default_language(&self) -> &'static str {
        "en"
    }
}

impl I18nEngine {
    fn resolve(&self, key: &str, lang: &str) -> String {
        if let Some(locale) = self.locales.get(lang) {
            if let Some(val) = locale.translations.get(key) {
                return val.clone();
            }
        }
        if let Some(locale) = self.locales.get(&self.fallback_lang) {
            if let Some(val) = locale.translations.get(key) {
                return val.clone();
            }
        }
        key.to_string()
    }
}

impl Default for I18nEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_locale(content: &str) -> Locale {
    let table: toml::value::Table = toml::from_str(content)
        .expect("Failed to parse locale");
    let locale_val = table.get("locale").and_then(|v| v.as_str()).unwrap_or("en");
    let mut translations = flatten_toml(&table, "");
    translations.remove("locale");
    Locale {
        locale: locale_val.to_string(),
        translations,
    }
}

fn locale_en() -> Locale { parse_locale(include_str!("../locales/en.toml")) }
fn locale_es() -> Locale { parse_locale(include_str!("../locales/es.toml")) }
fn locale_fr() -> Locale { parse_locale(include_str!("../locales/fr.toml")) }
fn locale_de() -> Locale { parse_locale(include_str!("../locales/de.toml")) }
fn locale_pt() -> Locale { parse_locale(include_str!("../locales/pt.toml")) }
fn locale_ru() -> Locale { parse_locale(include_str!("../locales/ru.toml")) }
fn locale_ja() -> Locale { parse_locale(include_str!("../locales/ja.toml")) }
fn locale_ko() -> Locale { parse_locale(include_str!("../locales/ko.toml")) }
fn locale_zh() -> Locale { parse_locale(include_str!("../locales/zh.toml")) }
fn locale_ar() -> Locale { parse_locale(include_str!("../locales/ar.toml")) }
fn locale_hi() -> Locale { parse_locale(include_str!("../locales/hi.toml")) }

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn translates_builtin_locales_and_fallback() {
        let engine = I18nEngine::new();
        assert_eq!(engine.supported_languages().len(), 11);
        let msg = engine.translate("msg.start", "en").await;
        assert!(!msg.is_empty());
        let fallback = engine.translate("msg.start", "xx").await;
        assert_eq!(fallback, msg);
    }
}
