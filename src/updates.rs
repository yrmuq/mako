// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use crate::Fault;
use serde::Deserialize;
use std::time::Duration;

#[derive(Default)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Failed(Fault),
}

impl Status {
    pub fn can_check(&self) -> bool {
        !matches!(self, Self::Checking)
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

fn version(value: &str) -> Option<[u64; 3]> {
    let parts = value.strip_prefix('v').unwrap_or(value).split('.');
    let parts: Vec<_> = parts
        .map(str::parse::<u64>)
        .collect::<Result<_, _>>()
        .ok()?;
    parts.try_into().ok()
}

fn installed_version(value: &str) -> Option<[u64; 3]> {
    let Some((base, build)) = value.split_once("-dev.") else {
        return version(value);
    };
    if build.is_empty() || build.starts_with('0') || !build.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    version(base)
}

fn available(release: Release, current: &str) -> Result<Option<String>, ()> {
    if release.draft || release.prerelease {
        return Err(());
    }
    let latest = version(&release.tag_name).ok_or(())?;
    let current = installed_version(current).ok_or(())?;
    Ok((latest > current).then_some(release.tag_name))
}

pub fn check() -> Result<Option<String>, Fault> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let body = agent
        .get("https://api.github.com/repos/yrmuq/mako/releases/latest")
        .header("User-Agent", concat!("mako/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| {
            Fault::new(
                "MAKO-UPDATE-0001",
                format!("GitHub release request failed: {error}"),
            )
        })?
        .body_mut()
        .read_to_string()
        .map_err(|error| {
            Fault::new(
                "MAKO-UPDATE-0002",
                format!("Could not read the GitHub release response: {error}"),
            )
        })?;
    available(
        serde_json::from_str(&body).map_err(|error| {
            Fault::new(
                "MAKO-UPDATE-0003",
                format!("Invalid GitHub release response: {error}"),
            )
        })?,
        env!("CARGO_PKG_VERSION"),
    )
    .map_err(|()| {
        Fault::new(
            "MAKO-UPDATE-0004",
            "GitHub did not return valid stable release metadata",
        )
    })
}

fn allowed_link(url: &str) -> bool {
    [
        "https://github.com/yrmuq/mako",
        "https://github.com/yrmuq/mako/releases/latest",
        "https://github.com/yrmuq/mako/blob/main/LICENSE",
    ]
    .contains(&url)
        || crate::about::parts().iter().any(|part| part.url == url)
}

pub fn open_link(url: &str) -> Result<(), zbus::Error> {
    if !allowed_link(url) {
        return Ok(());
    }
    static CONNECTION: std::sync::OnceLock<zbus::Connection> = std::sync::OnceLock::new();
    zbus::block_on(async {
        let connection = if let Some(connection) = CONNECTION.get() {
            connection
        } else {
            let new = zbus::Connection::session().await?;
            CONNECTION.get_or_init(|| new)
        };
        let portal = zbus::Proxy::new(
            connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.OpenURI",
        )
        .await?;
        let options = std::collections::HashMap::<&str, zbus::Variant<'_>>::new();
        let _: zbus::OwnedObjectPath = portal.call("OpenURI", &("", url, options)).await?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_limited_to_the_application_and_bundled_component_list() {
        for part in crate::about::parts() {
            assert!(allowed_link(&part.url));
        }
        assert!(allowed_link(
            "https://github.com/yrmuq/mako/releases/latest"
        ));
        for url in [
            "file:///etc/passwd",
            "https://github.com/yrmuq/mako.evil",
            "https://example.com",
            "javascript:alert(1)",
        ] {
            assert!(!allowed_link(url));
        }
    }

    #[test]
    fn only_newer_stable_versions_are_offered() {
        for (tag, prerelease, draft, expected) in [
            ("v0.10.0", false, false, Ok(Some("v0.10.0".into()))),
            ("v0.2.0", false, false, Ok(None)),
            ("v0.1.0", false, false, Ok(None)),
            ("v0.3.0", true, false, Err(())),
            ("v0.3.0", false, true, Err(())),
            ("v0.3.0-beta.1", false, false, Err(())),
            ("v0.3.0-dev.1", false, false, Err(())),
            ("invalid", false, false, Err(())),
        ] {
            for current in ["0.2.0", "0.2.0-dev.1", "0.2.0-dev.12"] {
                let release = Release {
                    tag_name: tag.into(),
                    prerelease,
                    draft,
                };
                assert_eq!(available(release, current), expected, "{current} -> {tag}");
            }
        }
    }

    #[test]
    fn rejects_invalid_development_numbers() {
        for build in ["", "0", "01", "+1", "-1", "1.2", "1-dev.2", "beta"] {
            assert_eq!(installed_version(&format!("0.2.0-dev.{build}")), None);
        }
    }
}
