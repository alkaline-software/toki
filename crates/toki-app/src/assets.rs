//! The pictures the window draws, from three places in turn.
//!
//! `Icon::new(IconName::…)` and `Icon::default().path(…)` resolve through
//! the app's `AssetSource`, and this one asks:
//!
//! - what the product carries itself, in `assets/`: `icon/`, the app's own
//!   icon at each size `scripts/make-icon.sh` writes, and `icons/`, what it
//!   alone draws (the weather, in parts colored apart, written by the
//!   studio's scripts from `scripts/icons/tools.tsv`; the menu bar item);
//! - the studio's icons (`icons`), the same in every product;
//! - the toolkit's own set.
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
    match Own::get(path).map(|f| f.data).or_else(|| icons::load(path)) {
        Some(Cow::Borrowed(b)) => b,
        _ => &[],
    }
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(own) = Own::get(path).map(|f| f.data).or_else(|| icons::load(path)) {
            return Ok(Some(own));
        }
        gpui_component_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut v = gpui_component_assets::Assets.list(path)?;
        v.extend(icons::list(path));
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
        let missing = icons::missing(concat!(env!("CARGO_MANIFEST_DIR"), "/src"), |path| Assets.load(path).ok().flatten().is_some());
        assert!(missing.is_empty(), "carried by nothing: {missing:?}");
    }

    /// A button's icon moves under the pointer and a segment's as it is
    /// chosen: all of them, or the one that does not reads as broken.
    #[test]
    fn no_icon_stands_still_among_the_moving() {
        let still = icons::moving::unmoved(concat!(env!("CARGO_MANIFEST_DIR"), "/src"), &["choice_pill", "small_pill", "lively"], &["segmented", "segmented_sized"]);
        assert!(still.is_empty(), "nothing to play: {still:?}; name them in the icons' draw/motion.txt, and a segment's in on.txt too");
    }

    /// One thing has one icon, in every menu and every row. The names listed
    /// say two things.
    #[test]
    fn a_name_has_one_icon() {
        const SAID_OF_TWO: &[&str] = &["system"];
        let apart: Vec<_> = icons::told_apart(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).into_iter().filter(|(name, _)| !SAID_OF_TWO.contains(&name.as_str())).collect();
        assert!(apart.is_empty(), "{apart:#?}");
    }

    /// What the toolkit draws by itself is of the studio's set too.
    #[test]
    fn the_toolkits_icons_are_the_studios() {
        let theirs: Vec<_> = gpui_component_assets::Assets.list("icons/").unwrap().into_iter().filter(|p| p.ends_with(".svg") && icons::load(p).is_none()).collect();
        assert!(theirs.is_empty(), "the toolkit's own: {theirs:?}");
    }

    #[test]
    fn the_app_icon_is_carried() {
        for size in ["icon/icon-128.png", "icon/icon-512.png"] {
            assert!(Own::get(size).is_some(), "{size}: run scripts/make-icon.sh");
        }
    }
}
