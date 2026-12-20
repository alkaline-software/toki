//! The pictures the window draws, over the set gpui-component ships.
//!
//! `Icon::new(IconName::…)` and `Icon::default().path(…)` resolve through
//! the app's `AssetSource`, and this one answers first for every file it
//! carries, then hands the rest to the toolkit's own set:
//!
//! - `icons/`: Tabler's outline icons (MIT, `TABLER-LICENSE` beside them),
//!   each under the name the toolkit asks for (`close.svg` is Tabler's
//!   `x`), so the icons the toolkit draws by itself are Tabler's too; the
//!   ones drawn here in Tabler's hand (`file-plus.svg`, the flags); and
//!   nothing else.
//! - `icon/`: the app's own icon at each size `scripts/make-icon.sh` writes.
//!
//! The folders are built in whole, so a file put there is served: no list
//! to keep beside them.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

#[derive(rust_embed::RustEmbed)]
#[folder = "assets"]
#[include = "icons/**"]
#[include = "icon/*.png"]
pub struct Own;

/// A picture's bytes, for what is drawn outside the window (the menu bar
/// item's menu). Built in, so they are the binary's own; empty for one not
/// carried.
pub fn bytes(path: &str) -> &'static [u8] {
    match Own::get(path).map(|f| f.data) {
        Some(Cow::Borrowed(b)) => b,
        _ => &[],
    }
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(f) = Own::get(path) {
            return Ok(Some(f.data));
        }
        gpui_component_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut v = gpui_component_assets::Assets.list(path)?;
        v.extend(Own::iter().filter(|p| p.starts_with(path)).map(|p| SharedString::from(p.into_owned())));
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon the window names by path is carried: one that is not
    /// draws nothing, and nothing says so.
    #[test]
    fn every_named_icon_is_carried() {
        let sources = [include_str!("main.rs"), include_str!("widgets.rs"), include_str!("card.rs"), include_str!("toki.rs"), include_str!("settings.rs"), include_str!("menu.rs"), include_str!("i18n.rs")];
        let mut missing = Vec::new();
        for src in sources {
            for (at, _) in src.match_indices("\"icons/") {
                let rest = &src[at + 1..];
                let path = &rest[..rest.find('"').unwrap_or(0)];
                if path.ends_with(".svg") && Own::get(path).is_none() {
                    missing.push(path.to_string());
                }
            }
        }
        assert!(missing.is_empty(), "not in assets/: {missing:?}");
    }

    #[test]
    fn the_app_icon_is_carried() {
        for size in ["icon/icon-128.png", "icon/icon-512.png"] {
            assert!(Own::get(size).is_some(), "{size}: run scripts/make-icon.sh");
        }
    }
}
