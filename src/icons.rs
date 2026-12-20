// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Clone)]
pub enum Graphic {
    Svg(iced::widget::svg::Handle),
    Bitmap(iced::widget::image::Handle),
}

use crate::config::{desktop_config_home, ini_value};

#[derive(Clone)]
pub struct Icon {
    pub image: Graphic,
    pub tint: bool,
    pub source: Option<String>,
}

#[derive(PartialEq, Eq)]
pub struct Theme {
    name: String,
    roots: Vec<PathBuf>,
    flatpak: bool,
}

impl Theme {
    pub fn load() -> Self {
        let config = desktop_config_home();
        let kde = fs::read_to_string(config.join("kdeglobals")).unwrap_or_default();
        let gtk = fs::read_to_string(config.join("gtk-3.0/settings.ini")).unwrap_or_default();
        let name = ini_value(&kde, "Icons", "Theme")
            .or_else(|| ini_value(&gtk, "Settings", "gtk-icon-theme-name"))
            .filter(|name| !name.is_empty())
            .unwrap_or("breeze");
        let flatpak = std::env::var_os("FLATPAK_ID").is_some();
        let roots = icon_roots(flatpak);
        Self {
            name: name.into(),
            roots,
            flatpak,
        }
    }

    pub fn icon(&self, name: &str) -> Option<Icon> {
        let mut visited = HashSet::new();
        let path = [&*self.name, "breeze", "hicolor"]
            .into_iter()
            .find_map(|theme| self.find(theme, name, &mut visited))?;
        let source = Some(path.display().to_string());
        if path.extension()?.to_str()? == "svg" {
            let svg = fs::read(path).ok()?;
            let tint = symbolic_svg(&String::from_utf8_lossy(&svg));
            Some(Icon {
                source,
                image: Graphic::Svg(iced::widget::svg::Handle::from_memory(svg)),
                tint,
            })
        } else {
            Some(Icon {
                source,
                image: Graphic::Bitmap(iced::widget::image::Handle::from_path(path)),
                tint: false,
            })
        }
    }

    fn find(&self, theme: &str, name: &str, visited: &mut HashSet<String>) -> Option<PathBuf> {
        if !relative(Path::new(theme)) || !visited.insert(theme.into()) {
            return None;
        }
        let paths: Vec<_> = self
            .roots
            .iter()
            .filter_map(|root| resolve_host_path(&root.join(theme), self.flatpak))
            .filter(|root| root.is_dir())
            .collect();
        let index = paths.iter().find_map(|path| {
            fs::read_to_string(resolve_icon_file(&path.join("index.theme"), self.flatpak)?).ok()
        })?;
        let mut dirs: Vec<_> = ["Directories", "ScaledDirectories"]
            .into_iter()
            .flat_map(|key| list(ini_value(&index, "Icon Theme", key)))
            .filter(|dir| relative(Path::new(dir)))
            .collect();

        let mut sections = std::collections::HashMap::new();
        let mut section = "";
        for line in index.lines().map(str::trim) {
            if let Some(title) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = title;
            } else if let Some((key, value)) = line.split_once('=') {
                if let Ok(n) = value.trim().parse::<i32>() {
                    match key.trim() {
                        "Size" => sections.entry(section).or_insert((22, 1)).0 = n,
                        "Scale" => sections.entry(section).or_insert((22, 1)).1 = n,
                        _ => {}
                    }
                }
            }
        }
        dirs.sort_by_cached_key(|dir| {
            let (size, scale) = sections.get(dir).copied().unwrap_or((22, 1));
            (scale != 1, size.abs_diff(22))
        });
        for dir in dirs {
            for root in &paths {
                let folder = root.join(dir);
                let folder = if self.flatpak && !folder.is_dir() {
                    let Some(resolved) = resolve_host_path(&folder, true) else {
                        continue;
                    };
                    resolved
                } else {
                    folder
                };
                for ext in ["svg", "png"] {
                    if let Some(path) =
                        resolve_icon_file(&folder.join(format!("{name}.{ext}")), self.flatpak)
                    {
                        return Some(path);
                    }
                }
            }
        }
        let mut parents = list(ini_value(&index, "Icon Theme", "Inherits"));
        parents.find_map(|parent| self.find(parent, name, visited))
    }
}

fn icon_roots(flatpak: bool) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = std::env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(home).join("icons"));
    }
    roots.push(
        crate::config::home()
            .join(".local")
            .join("share")
            .join("icons"),
    );
    roots.push(crate::config::home().join(".icons"));
    if flatpak {
        roots.push(PathBuf::from("/run/host/user-share/icons"));
        roots.push(PathBuf::from("/run/host/share/icons"));
    }
    if let Some(paths) = std::env::var_os("XDG_DATA_DIRS") {
        for dir in std::env::split_paths(&paths) {
            roots.push(dir.join("icons"));
        }
    }
    roots.push(PathBuf::from("/usr/share/icons"));
    roots.push(PathBuf::from("/usr/local/share/icons"));
    let mut seen = HashSet::new();
    roots.retain(|p| p.is_absolute() && seen.insert(p.clone()));
    roots
}

fn remap_host_icon_path(target: &Path) -> Option<PathBuf> {
    if let Ok(rest) = target.strip_prefix("/usr/share/icons") {
        return Some(Path::new("/run/host/share/icons").join(rest));
    }
    if let Some(host_data) = std::env::var_os("HOST_XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        if let Ok(rest) = target.strip_prefix(host_data.join("icons")) {
            return Some(Path::new("/run/host/user-share/icons").join(rest));
        }
    }
    let user_icons = crate::config::home()
        .join(".local")
        .join("share")
        .join("icons");
    if let Ok(rest) = target.strip_prefix(&user_icons) {
        return Some(Path::new("/run/host/user-share/icons").join(rest));
    }
    None
}

fn resolve_host_path(path: &Path, flatpak: bool) -> Option<PathBuf> {
    if !flatpak {
        return Some(path.to_path_buf());
    }
    // Remap absolute symlink targets even when an intermediate directory is a link.
    let mut pending = path.to_path_buf();
    for _ in 0..=32 {
        let mut current = PathBuf::new();
        let mut parts = pending.components();
        let mut redirect = None;
        while let Some(part) = parts.next() {
            if part == Component::ParentDir {
                current.pop();
                continue;
            }
            current.push(part);
            if let Ok(target) = fs::read_link(&current) {
                current.pop();
                current.push(remap_host_icon_path(&target).unwrap_or(target));
                if !parts.as_path().as_os_str().is_empty() {
                    current.push(parts.as_path());
                }
                redirect = Some(current.clone());
                break;
            }
        }
        let Some(next) = redirect else {
            return Some(current);
        };
        pending = next;
    }
    None
}

fn resolve_icon_file(path: &Path, flatpak: bool) -> Option<PathBuf> {
    if !flatpak {
        return path.is_file().then(|| path.to_path_buf());
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_file() {
        return Some(path.to_path_buf());
    }
    if meta.file_type().is_symlink() {
        let resolved = resolve_host_path(path, true)?;
        return resolved.is_file().then_some(resolved);
    }
    None
}

fn relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn list(value: Option<&str>) -> impl Iterator<Item = &str> {
    value
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn symbolic_svg(svg: &str) -> bool {
    let svg = svg.to_ascii_lowercase();
    if svg.contains("currentcolor") || svg.contains("colorscheme-") {
        return true;
    }
    let colors: HashSet<_> = [
        "fill=\"",
        "fill='",
        "fill:",
        "stroke=\"",
        "stroke='",
        "stroke:",
    ]
    .into_iter()
    .flat_map(|key| svg.split(key).skip(1))
    .map(|color| {
        color
            .trim_start()
            .split(|c: char| matches!(c, '"' | '\'' | ';' | '}') || c.is_whitespace())
            .next()
            .unwrap_or("")
    })
    .filter(|color| !matches!(*color, "" | "none" | "transparent"))
    .collect();
    colors.len() <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpak_resolves_host_symlinks_and_rejects_cycles() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let link = temp.path().join("control.svg");
        symlink("/usr/share/icons/theme/control.svg", &link).unwrap();
        assert_eq!(
            resolve_host_path(&link, true).unwrap(),
            Path::new("/run/host/share/icons/theme/control.svg")
        );
        assert_eq!(
            remap_host_icon_path(&crate::config::home().join(".local/share/icons/test.svg"))
                .unwrap(),
            Path::new("/run/host/user-share/icons/test.svg")
        );
        let cycle = temp.path().join("loop");
        symlink("loop", &cycle).unwrap();
        assert!(resolve_host_path(&cycle, true).is_none());
    }

    #[test]
    fn themed_icon_lookup_follows_inheritance_and_preserves_multicolor_art() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        for (theme, parent) in [("custom", "base"), ("base", "")] {
            fs::create_dir_all(root.join(theme).join("22/actions")).unwrap();
            fs::write(
                root.join(theme).join("index.theme"),
                format!(
                "[Icon Theme]\nDirectories=22/actions\nInherits={parent}\n[22/actions]\nSize=22\n"
            ),
            )
            .unwrap();
        }
        let pin = root.join("base/22/actions/window-pin.svg");
        fs::write(
            &pin,
            r##"<svg><path fill="#123456"/><path fill="#abcdef"/></svg>"##,
        )
        .unwrap();
        let theme = Theme {
            name: "custom".into(),
            roots: vec![root.to_owned()],
            flatpak: false,
        };
        assert_eq!(
            theme.find("custom", "window-pin", &mut HashSet::new()),
            Some(pin)
        );
        assert!(!symbolic_svg(
            r##"<svg><path fill="#123456"/><path fill="#abcdef"/></svg>"##
        ));
        assert!(symbolic_svg(r#"<svg><path fill="currentColor"/></svg>"#));
    }
}
