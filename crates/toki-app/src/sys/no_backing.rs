//! Where the system has no blur for Toki to lay under a window: the same
//! names, doing nothing (`backing.rs` has the Mac's).

#[derive(Clone, Copy, PartialEq)]
pub struct Laid {
    pub bubble: crate::bubble::Bubble,
    pub size: (f32, f32),
    pub dark: bool,
    pub glass: bool,
    pub ground: gpui::Hsla,
    pub edge: gpui::Hsla,
}

pub struct Backing;

impl Backing {
    pub fn new(_window: &gpui::Window) -> Option<Self> {
        None
    }

    pub fn lay(&self, _now: Laid) {}
}
