//! The file browser: the panel that asks for a file or a place to save, the
//! studio's own (`crates/file-browser`, one source for every product), with
//! what is Toki's of it: the language, where its state is kept, the folders
//! used last, and pictures drawn small while the person's is chosen. The
//! person may have the system's in its place (Settings, General).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use file_browser::{Ask, Host, Kept, Pictures, Want};
use gpui::{App, AppContext as _, Context, Div, Entity, ImageCacheError, ImageSource, InteractiveElement as _, RenderImage, Resource, Stateful, Window};

use crate::i18n::t;
use crate::sys;
use crate::ui_state::UiState;

/// `file_browser` in the settings, for the system's.
pub const SYSTEM: &str = "system";

/// Which of the two it is: asked while the window itself is at work, so it
/// is not read out of it.
static IS_SYSTEM: AtomicBool = AtomicBool::new(false);

pub fn take(kind: &str) {
    // The system's panel is a window of the system's, which nothing holds aside.
    IS_SYSTEM.store(kind == SYSTEM && !sys::behind(), Ordering::Relaxed);
}

pub fn install(cx: &mut App) {
    file_browser::install(Rc::new(Toki), cx);
    cx.bind_keys(file_browser::key_bindings());
}

struct Toki;

impl Host for Toki {
    fn app(&self) -> &'static str {
        "Toki"
    }

    fn language(&self) -> &'static str {
        crate::i18n::lang()
    }

    fn hold(&self) -> PathBuf {
        toki_core::paths::state_dir().join("held")
    }

    fn trash(&self, path: &Path) -> Result<(), String> {
        sys::trash(path)
    }

    fn reveal(&self, path: &Path) {
        sys::reveal(path);
    }

    fn kept(&self) -> Kept {
        UiState::load().browser
    }

    fn keep(&self, kept: Kept, _: &mut App) {
        let mut ui = UiState::load();
        ui.browser = kept;
        ui.save();
    }

    fn system(&self, _: &App) -> bool {
        IS_SYSTEM.load(Ordering::Relaxed)
    }

    fn pictures(&self, cx: &mut App) -> Option<Rc<dyn Pictures>> {
        let small = cx.new(|_| Small::default());
        // What the panel drew goes from the display's memory with it.
        cx.observe_release(&small, |small, cx| {
            for picture in std::mem::take(&mut small.here).into_values().flatten().flatten() {
                cx.drop_image(picture, None);
            }
        })
        .detach();
        Some(Rc::new(Drawn(small)))
    }

    fn root(&self, panel: Stateful<Div>) -> Stateful<Div> {
        panel.on_action(|_: &crate::CloseWindow, window, _| window.remove_window())
    }

    fn opened(&self, window: &mut Window) {
        if std::env::var_os("TOKI_GO").is_some() {
            sys::keep_on_top(window);
        }
    }

    fn comes_forward(&self) -> bool {
        !crate::sys::behind()
    }
}

/// The pictures one panel draws, each decoded once off the main thread at
/// the size it is drawn and let go with the panel.
#[derive(Default)]
struct Small {
    here: HashMap<(PathBuf, u32), Option<Result<Arc<RenderImage>, ImageCacheError>>>,
}

impl Small {
    fn get(&mut self, path: &Path, most: u32, window: &mut Window, cx: &mut Context<Self>) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let key = (path.to_path_buf(), most);
        if let Some(got) = self.here.get(&key) {
            return got.clone();
        }
        self.here.insert(key.clone(), None);
        let (from, view) = (key.0.clone(), window.current_view());
        let made = cx.background_spawn(async move { draw_small(&from, most) });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                this.here.insert(key, Some(made));
                App::notify(cx, view);
            });
        })
        .detach();
        None
    }
}

/// A picture as the window draws one, its longer side at most `most` (0 for
/// all of it), turned as its camera says.
fn draw_small(path: &Path, most: u32) -> Result<Arc<RenderImage>, ImageCacheError> {
    let failed = |e: String| ImageCacheError::Asset(e.into());
    let made = readable(path).map_err(failed)?;
    let mut picture = open_picture(&made.0).map_err(|e| failed(e.to_string()))?;
    if most > 0 && picture.width().max(picture.height()) > most {
        picture = picture.thumbnail(most, most);
    }
    let mut drawn = picture.into_rgba8();
    // The window's pictures are blue first.
    drawn.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(drawn)])))
}

fn open_picture(path: &Path) -> image::ImageResult<image::DynamicImage> {
    use image::ImageDecoder as _;
    let mut decoder = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let turn = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture = image::DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(turn);
    Ok(picture)
}

/// A file the app can read a picture from: the file itself, or a copy made
/// of it, gone once this is.
pub struct Readable(pub PathBuf, bool);

impl Drop for Readable {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

/// A photograph of an iPhone's is read by the system's own reader, as a
/// picture everything reads. Slow: called off the window's thread.
pub fn readable(path: &Path) -> Result<Readable, String> {
    if !has_ending(&path.to_string_lossy(), &SYSTEMS) {
        return Ok(Readable(path.to_path_buf(), false));
    }
    static MADE: AtomicU64 = AtomicU64::new(0);
    let dir = toki_core::paths::cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let to = Readable(dir.join(format!("picture-{}-{}.png", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed))), true);
    let out = toki_core::process::command("/usr/bin/sips").args(["-s", "format", "png", "-Z", "1024"]).arg(path).arg("--out").arg(&to.0).output().map_err(|e| e.to_string())?;
    if out.status.success() && to.0.is_file() { Ok(to) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

struct Drawn(Entity<Small>);

impl Pictures for Drawn {
    fn draws(&self, name: &str) -> bool {
        is_picture(name)
    }

    fn source(&self, from: ImageSource, most: u32) -> ImageSource {
        let ImageSource::Resource(Resource::Path(path)) = from else { return from };
        let small = self.0.clone();
        ImageSource::Custom(Arc::new(move |window, cx| small.update(cx, |s, cx| s.get(&path, most, window, cx))))
    }

    fn is_empty(&self, cx: &App) -> bool {
        self.0.read(cx).here.is_empty()
    }
}

/// Pictures the system reads and the app does not.
const SYSTEMS: [&str; 3] = ["heic", "heif", "avif"];

/// Whether a file of this name can be the person's picture.
pub fn is_picture(name: &str) -> bool {
    has_ending(name, &["png", "jpg", "jpeg", "gif", "webp", "tif", "tiff", "bmp"]) || cfg!(target_os = "macos") && has_ending(name, &SYSTEMS)
}

/// Whether a file of this name is a calendar.
pub fn is_calendar(name: &str) -> bool {
    has_ending(name, &["ics", "ical", "ifb", "vcs"])
}

fn has_ending(name: &str, endings: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, e)| !stem.is_empty() && endings.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The files chosen; none where the person let it be.
async fn files(answer: file_browser::Answer) -> Option<Vec<PathBuf>> {
    Some(answer.await.ok()??.files()).filter(|f| !f.is_empty())
}

/// A picture of the person.
pub fn picture(cx: &mut App) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    let asked = files(file_browser::ask(Ask::new("picture", Want::Files { many: false }, t("Choose a Picture"), "icons/image.svg", t("Choose")).takes(is_picture), cx));
    async move { asked.await?.into_iter().next() }
}

/// Calendar files to put in.
pub fn calendars(cx: &mut App) -> impl std::future::Future<Output = Option<Vec<PathBuf>>> + use<> {
    files(file_browser::ask(Ask::new("import", Want::Files { many: true }, t("Import"), "icons/file-import.svg", t("Import")).takes(is_calendar), cx))
}

/// A place for a calendar file of this name.
pub fn save_calendar(name: &str, cx: &mut App) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    let asked = files(file_browser::ask(Ask::new("export", Want::Save { name: name.into() }, t("Export"), "icons/file-export.svg", t("Export")).takes(is_calendar), cx));
    async move { asked.await?.into_iter().next() }
}

#[cfg(test)]
mod tests {
    use super::{is_calendar, is_picture};

    #[test]
    fn a_file_is_taken_by_its_name() {
        assert!(is_picture("me.JPEG") && is_picture("a.b.png") && !is_picture("me.pdf") && !is_picture("png"));
        assert!(is_calendar("trip.ics") && !is_calendar(".ics") && is_calendar("Trip.ICS") && !is_calendar("trip.txt"));
    }
}
