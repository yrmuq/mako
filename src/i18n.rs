// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

//! Catalog lines are `id = English original = translated text`.
//! A missing, empty or mismatched entry falls back to the English original.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;

pub const ID_NAME: u32 = 1;
pub const ID_QUIT: u32 = 9;

const ENGLISH: &str = include_str!("../languages/English.ini");
const RUSSIAN: &str = include_str!("../languages/Russian.ini");

#[derive(Clone, Debug)]
struct Entry {
    english: String,
    text: String,
}

#[derive(Clone, Debug)]
pub struct Catalog {
    entries: HashMap<u32, Entry>,
}

impl Catalog {
    pub fn load(code: &str) -> Self {
        let english = parse(ENGLISH);
        let selected = read_external(code)
            .as_deref()
            .map(parse)
            .unwrap_or_else(|| {
                if code == "ru" {
                    parse(RUSSIAN)
                } else {
                    english.clone()
                }
            });
        merge(english, selected)
    }

    pub fn text(&self, id: u32) -> &str {
        self.entries
            .get(&id)
            .map(|entry| entry.text.as_str())
            .filter(|text| !text.is_empty())
            .unwrap_or("")
    }

    pub fn by_original<'a>(&'a self, original: &'a str) -> &'a str {
        self.entries
            .values()
            .find(|entry| entry.english == original)
            .map_or(original, |entry| entry.text.as_str())
    }

    pub fn fault(&self, error: &crate::Fault) -> String {
        let id = match error.code {
            "MAKO-IMPORT-0001" => 83,
            "MAKO-IMPORT-0002" => 84,
            "MAKO-IMPORT-0003" => 85,
            "MAKO-IMPORT-0004" => 86,
            "MAKO-IMPORT-0005" => 87,
            "MAKO-PACK-0001" => 88,
            "MAKO-PACK-0002" => 89,
            "MAKO-PACK-0003" => 90,
            "MAKO-PACK-0004" => 91,
            "MAKO-PACK-0005" => 92,
            "MAKO-PACK-0006" => 93,
            "MAKO-PACK-0007" => 94,
            "MAKO-PACK-0008" => 95,
            "MAKO-PACK-0009" => 96,
            "MAKO-PACK-0010" => 97,
            "MAKO-PACK-0011" => 98,
            "MAKO-UPDATE-0001" => 99,
            "MAKO-UPDATE-0002" => 100,
            "MAKO-UPDATE-0003" => 101,
            "MAKO-UPDATE-0004" => 102,
            "MAKO-WEATHER-0001" => 103,
            "MAKO-WEATHER-0002" => 104,
            "MAKO-WEATHER-0003" => 105,
            "MAKO-WEATHER-0004" => 106,
            "MAKO-WEATHER-0005" => 107,
            "MAKO-WEATHER-0006" => 108,
            "MAKO-WORLD-0002" => 109,
            "MAKO-PACK-0012" => 110,
            "MAKO-UI-0009" => 111,
            _ => return error.to_string(),
        };
        format!("{} · {}", error.code, self.text(id))
    }
}

pub fn system_code() -> &'static str {
    for key in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = env::var(key) else {
            continue;
        };
        if let Some(code) = supported_locale(&value) {
            return code;
        }
    }
    "en"
}

fn supported_locale(value: &str) -> Option<&'static str> {
    value.split([':', ';']).find_map(|piece| {
        let lang = piece.trim().split(['_', '.', '@']).next()?;
        match lang.to_ascii_lowercase().as_str() {
            "ru" => Some("ru"),
            "en" | "c" | "posix" => Some("en"),
            _ => None,
        }
    })
}

fn merge(english: Catalog, selected: Catalog) -> Catalog {
    let entries = english
        .entries
        .into_iter()
        .map(|(id, source)| {
            let translation = selected.entries.get(&id).filter(|found| {
                found.english == source.english
                    && !found.text.is_empty()
                    && !placeholders_differ(&source.english, &found.text)
            });
            let entry = translation.cloned().unwrap_or_else(|| Entry {
                text: source.english.clone(),
                english: source.english,
            });
            (id, entry)
        })
        .collect();
    Catalog { entries }
}

fn placeholders_differ(english: &str, translated: &str) -> bool {
    fn names(text: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let bytes = text.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'{' {
                if let Some(end) = text[index + 1..].find('}') {
                    found.push(&text[index + 1..index + 1 + end]);
                    index += end + 2;
                    continue;
                }
            }
            index += 1;
        }
        found.sort_unstable();
        found
    }
    names(english) != names(translated)
}

fn read_external(code: &str) -> Option<String> {
    let name = if code == "ru" {
        "Russian.ini"
    } else {
        "English.ini"
    };
    for directory in language_dirs() {
        let path = directory.join(name);
        if !path.starts_with(&directory) {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path) {
            return Some(text);
        }
    }
    None
}

fn language_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(value) = env::var_os("MAKO_LANGUAGES") {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            dirs.push(path);
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.join("../share/mako/languages"));
        }
    }
    dirs.push(PathBuf::from("/usr/share/mako/languages"));
    dirs
}

fn parse(text: &str) -> Catalog {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut entries = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let Some((id, rest)) = line.split_once('=') else {
            continue;
        };
        let Some((english, translated)) = rest.split_once('=') else {
            continue;
        };
        let Ok(id) = id.trim().parse::<u32>() else {
            continue;
        };
        entries.insert(
            id,
            Entry {
                english: english.trim().to_string(),
                text: translated.trim().to_string(),
            },
        );
    }
    Catalog { entries }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_table_has_a_translation_for_each_integration() {
        let catalog = merge(parse(ENGLISH), parse(RUSSIAN));
        let parts = crate::about::parts();
        assert!(!parts.is_empty());
        for part in parts {
            assert_ne!(catalog.by_original(&part.detail), part.detail);
        }
    }

    #[test]
    fn russian_catalog_translates_quit() {
        let catalog = parse(RUSSIAN);
        assert_eq!(catalog.text(ID_QUIT), "Выход");
        assert_eq!(catalog.text(ID_NAME), "Медведь");
        assert_eq!(catalog.text(11), "Размер");
    }

    #[test]
    fn mismatched_english_side_falls_back() {
        let external = "9 = Exit = Выйти\n";
        let merged = merge(parse(ENGLISH), parse(external));
        assert_eq!(merged.text(ID_QUIT), "Quit");
    }

    #[test]
    fn empty_translation_falls_back() {
        let external = "9 = Quit =\n";
        let merged = merge(parse(ENGLISH), parse(external));
        assert_eq!(merged.text(ID_QUIT), "Quit");
    }

    #[test]
    fn fault_keeps_the_code_and_uses_the_selected_catalog() {
        let catalog = merge(parse(ENGLISH), parse(RUSSIAN));
        let fault = crate::Fault::new("MAKO-IMPORT-0002", "technical details");
        assert_eq!(
            catalog.fault(&fault),
            "MAKO-IMPORT-0002 · Выбранный ZIP-архив превышает допустимый размер."
        );
    }

    #[test]
    fn detects_russian_locale_form() {
        assert_eq!(supported_locale("de:ru_RU.UTF-8"), Some("ru"));
        assert_eq!(supported_locale("en:ru"), Some("en"));
        assert_eq!(supported_locale("fr"), None);
    }
}
