//! The person's picture and name, at the main window's foot and in
//! General. They are the studio's, kept once for every app in
//! `~/.alkaline/you/` (`toki_core::you`): set here, every app shows them,
//! and set in another app, Toki shows them when it is next looked at.

use std::path::PathBuf;

use gpui::*;
use gpui_component::ActiveTheme as _;

use crate::i18n::t;
use crate::toki::Toki;

thread_local! {
    static ACCOUNT: String = crate::sys::user_first_name();
}

impl Toki {
    /// The person read again, as another app may have changed them: at
    /// launch, as the main window opens or comes to the front, and as the
    /// settings open.
    pub(crate) fn read_you(&mut self, cx: &mut Context<Self>) {
        let you = toki_core::you::read();
        if you != self.you {
            self.you = you;
            if let Some(input) = self.name_input.clone() {
                let name = self.you.name.clone();
                // The field is the settings window's; its words change
                // there, and only when they differ from what it holds.
                if let Some(handle) = self.settings {
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, window, cx| {
                            input.update(cx, |s, cx| {
                                if s.value().trim() != name {
                                    s.set_value(name, window, cx);
                                }
                            })
                        });
                    });
                }
            }
            cx.notify();
        }
    }

    /// What Toki kept of the person before the studio kept them once: it
    /// becomes the person's while the person has nothing yet, and Toki
    /// forgets its own either way.
    pub(crate) fn adopt_you(&mut self) {
        let (name, picture) = (self.cfg.app.user_name.clone(), self.cfg.app.avatar.clone());
        if name.is_empty() && picture.is_empty() {
            return;
        }
        let file = PathBuf::from(&picture);
        toki_core::you::adopt(&name, (!picture.is_empty()).then_some(file.as_path()));
        let _ = toki_core::config::Config::edit(|c| {
            c.app.user_name.clear();
            c.app.avatar.clear();
        });
        (self.cfg.app.user_name, self.cfg.app.avatar) = (String::new(), String::new());
        if file.starts_with(toki_core::paths::root().join("avatar")) {
            let _ = std::fs::remove_dir_all(toki_core::paths::root().join("avatar"));
        }
    }

    /// The name at the sidebar's foot: the one the person gave, or the
    /// first of the account's.
    pub(crate) fn user_name(&self) -> String {
        if self.you.name.is_empty() { ACCOUNT.with(|a| a.clone()) } else { self.you.name.clone() }
    }

    /// The picture on a disc of that size, or the name's first letter on
    /// the accent when there is none.
    pub(crate) fn avatar(&self, size: f32, cx: &App) -> Div {
        let theme = cx.theme();
        let disc = div().size(px(size)).rounded_full().flex_shrink_0().overflow_hidden();
        if let Some(path) = self.you.picture_at(size as u32).filter(|p| p.is_file()) {
            return disc.child(img(path).size(px(size)).rounded_full().object_fit(ObjectFit::Cover));
        }
        let initial = self.user_name().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "T".into());
        disc.bg(theme.primary).flex().items_center().justify_center().text_size(px(size * 0.46)).font_weight(FontWeight::SEMIBOLD).text_color(theme.primary_foreground).child(initial)
    }

    /// Ask the system's panel for a picture, and keep it.
    pub(crate) fn pick_avatar(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(t("Choose").into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(from) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.use_avatar(Some(from), cx));
        })
        .detach();
    }

    /// That file kept as the person's picture, or none: cut off the main
    /// thread; a file that is no picture says so in General.
    pub(crate) fn use_avatar(&mut self, from: Option<PathBuf>, cx: &mut Context<Self>) {
        let made = cx.background_spawn(async move { toki_core::you::set_picture(from.as_deref()) });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                match made {
                    Ok(you) => {
                        this.you = you;
                        this.avatar_said = None;
                    }
                    Err(why) => {
                        this.avatar_said = Some(why);
                        this.avatar_said_at.set(crate::settings::Said::New);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The name's field in General, made with the settings' window, which
    /// it belongs to; each change is kept as it is typed.
    pub(crate) fn name_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<gpui_component::input::InputState> {
        use gpui_component::input::{InputEvent, InputState};
        if let Some(input) = &self.name_input {
            return input.clone();
        }
        let (account, given) = (ACCOUNT.with(|a| a.clone()), self.you.name.clone());
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(if account.is_empty() { t("Your name").to_string() } else { account });
            s.set_value(given, window, cx);
            s
        });
        cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                let name = input.read(cx).value().trim().to_string();
                if name != this.you.name {
                    let _ = toki_core::you::set_name(&name);
                    this.you.name = name;
                    cx.notify();
                }
            }
        })
        .detach();
        self.name_input = Some(input.clone());
        input
    }
}
