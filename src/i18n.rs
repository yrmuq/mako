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
    pub code: String,
    entries: HashMap<u32, Entry>,
}

impl Catalog {
    pub fn load(languages: &[Language], choice: &str) -> Self {
        let selected = match choice {
            "system" => ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
                .into_iter()
                .filter_map(|key| env::var(key).ok())
                .find_map(|value| match_locale(languages, &value)),
            _ => languages.iter().find(|lang| lang.code == choice),
        };
        let english = parse(ENGLISH);
        if let Some(selected) = selected {
            let mut catalog = merge(english, parse(&selected.data));
            catalog.code.clone_from(&selected.code);
            catalog
        } else {
            english
        }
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
            "MAKO-CFG-0001" | "MAKO-CFG-0002" | "MAKO-CFG-0003" | "MAKO-CFG-0004" => 163,
            "MAKO-CFG-0005" | "MAKO-CFG-0007" | "MAKO-CFG-0008" => 170,
            "MAKO-UI-0010" => 139,
            "MAKO-UI-0012" => 172,
            "MAKO-UI-0005" => 164,
            "MAKO-UI-0002" => 165,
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

pub struct Language {
    pub code: String,
    pub label: String,
    data: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub code: String,
    label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub fn choices(languages: &[Language], system: String) -> Vec<Choice> {
    let mut list = vec![Choice {
        code: "system".to_string(),
        label: system.clone(),
    }];
    for language in languages {
        let duplicate = language.label == system
            || languages
                .iter()
                .any(|other| other.label == language.label && other.code != language.code);
        let label = if duplicate {
            format!("{} ({})", language.label, language.code)
        } else {
            language.label.clone()
        };
        list.push(Choice {
            code: language.code.clone(),
            label,
        });
    }
    list
}

pub fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 35
        && code
            .split(['-', '_'])
            .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric()))
}

fn match_locale<'a>(languages: &'a [Language], value: &str) -> Option<&'a Language> {
    value.split([':', ';']).find_map(|piece| {
        let name = piece
            .trim()
            .split(['.', '@'])
            .next()?
            .to_ascii_lowercase()
            .replace('_', "-");
        let name = match name.as_str() {
            "c" | "posix" => "en",
            other => other,
        };
        let base = name.split('-').next()?;
        languages
            .iter()
            .find(|l| l.code == name)
            .or_else(|| languages.iter().find(|l| l.code == base))
            .or_else(|| {
                languages
                    .iter()
                    .find(|l| l.code.split('-').next() == Some(base))
            })
    })
}

pub fn languages() -> Vec<Language> {
    discover(language_dirs())
}

fn discover(directories: Vec<PathBuf>) -> Vec<Language> {
    let mut found = Vec::new();
    for dir in directories {
        let Ok(root) = dir.canonicalize() else {
            continue;
        };
        let Ok(files) = fs::read_dir(&root) else {
            continue;
        };
        let mut paths: Vec<_> = files
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "ini"))
            .collect();
        paths.sort();
        for path in paths {
            let Ok(file) = path.canonicalize() else {
                continue;
            };
            if !file.starts_with(&root) || !file.is_file() {
                continue;
            }
            if let Ok(data) = fs::read_to_string(file) {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                add_language(&mut found, data, stem);
            }
        }
    }
    add_language(&mut found, ENGLISH.into(), "English");
    add_language(&mut found, RUSSIAN.into(), "Russian");
    found.sort_by(|a, b| (a.code != "en", &a.label).cmp(&(b.code != "en", &b.label)));
    found
}

fn add_language(languages: &mut Vec<Language>, data: String, stem: &str) {
    let field = |key| {
        data.trim_start_matches('\u{feff}')
            .lines()
            .find_map(|line| {
                let (k, v) = line.trim().strip_prefix(';')?.split_once('=')?;
                (key == k.trim() && !v.trim().is_empty()).then_some(v.trim())
            })
    };
    let fallback = match stem {
        "English" => "en",
        "Russian" => "ru",
        _ => stem,
    };
    let code = field("code")
        .unwrap_or(fallback)
        .to_ascii_lowercase()
        .replace('_', "-");
    if code == "system" || !valid_code(&code) || languages.iter().any(|l| l.code == code) {
        return;
    }
    let label = match code.as_str() {
        "ru" => "Русский",
        "en" => "English",
        _ => field("name").unwrap_or(stem),
    }
    .to_owned();
    languages.push(Language { code, label, data });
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
    Catalog {
        entries,
        code: "en".into(),
    }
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
    Catalog {
        entries,
        code: "en".into(),
    }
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
    fn repeated_language_names_have_distinct_codes_and_labels() {
        let mut languages = Vec::new();
        for code in ["pt-br", "pt-pt"] {
            add_language(
                &mut languages,
                format!("; code = {code}\n; name = Português\n"),
                "",
            );
        }
        let list = choices(&languages, "System".into());
        assert_eq!(list[1].to_string(), "Português (pt-br)");
        assert_eq!(list[2].to_string(), "Português (pt-pt)");
        assert_eq!(Catalog::load(&languages, &list[2].code).code, "pt-pt");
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
    fn installed_languages_match_locale_and_reject_external_links() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("languages");
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("Deutsch.ini"),
            "\u{feff}; code = de\n; name = Deutsch\n9 = Quit = Beenden\n",
        )
        .unwrap();
        let outside = home.path().join("outside.ini");
        fs::write(&outside, "; code = fr\n9 = Quit = Quitter").unwrap();
        std::os::unix::fs::symlink(outside, dir.join("French.ini")).unwrap();
        let langs = discover(vec![dir]);
        assert_eq!(langs.len(), 3);
        assert_eq!(match_locale(&langs, "fr:ru_RU.UTF-8").unwrap().code, "ru");
        assert_eq!(match_locale(&langs, "de_DE:ru").unwrap().label, "Deutsch");
        assert_eq!(match_locale(&langs, "en:ru").unwrap().code, "en");
        assert!(match_locale(&langs, "fr").is_none());
        let selected = Catalog::load(&langs, "de");
        assert_eq!(selected.text(9), "Beenden");
        assert_eq!(selected.text(2), "Language");
        assert!(!valid_code("../secret"));
    }
}
