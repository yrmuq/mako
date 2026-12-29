// Only stable packages opt in to the existing profile.
pub const DEV: bool = !cfg!(feature = "stable");
pub const NAME: &str = if DEV { "mako dev" } else { "mako" };
pub const SLUG: &str = if DEV { "mako-dev" } else { "mako" };
pub const ID: &str = if DEV {
    "io.github.yrmuq.mako.Devel"
} else {
    "io.github.yrmuq.mako"
};
pub const TITLE: &str = if DEV {
    "mako-chibis dev"
} else {
    "mako-chibis"
};
pub const PANEL: &str = if DEV {
    "mako-chibis-dev"
} else {
    "mako-chibis"
};

#[test]
fn channel_matches_packaging() {
    let profile = include_str!("../.github/project.yml");
    let field = if DEV { "dev_id" } else { "id" };
    assert!(profile
        .lines()
        .any(|line| line.trim() == format!("{field}: {ID}")));
    let suffix = if DEV { " dev" } else { "" };
    assert_eq!(NAME, format!("mako{suffix}"));
    assert_eq!(TITLE, format!("mako-chibis{suffix}"));
    assert_eq!(SLUG, NAME.replace(' ', "-"));
    assert_eq!(PANEL, TITLE.replace(' ', "-"));
}
