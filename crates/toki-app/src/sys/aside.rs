//! A script's copy kept out of the person's way (`TOKI_BEHIND` with
//! `TOKI_GO`, `docs/probing.md`): its windows past the screen's edge, no icon
//! in the Dock or the menu bar, and the keyboard left where it is.
//!
//! Toki's card and what opens beside it are panels that take the keyboard
//! while another app is in front, and windows are opened, moved and brought
//! forward in many places, one of them in the file browser's own crate. So
//! it is held at the one gate they all go through, the classes gpui makes its
//! windows from: none of them can take the keyboard, and wherever one is put
//! it stands aside before it is ordered in. A window wholly out of sight is
//! not drawn by the system, so a strip a point wide stays on the screen.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;

use objc2::ffi::class_replaceMethod;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, NSObjectProtocol, Sel};
use objc2::{msg_send, sel, ClassType, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSPanel, NSScreen, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};

thread_local! {
    /// Where each window was asked to stand, by its address: its top left as
    /// AppKit counts, for what is placed beside it.
    static ASKED: RefCell<HashMap<usize, NSPoint>> = RefCell::default();
}

/// Where a window's top left goes: a point in from the right edge of the
/// screen farthest right, and a point over its foot, or as many as
/// `TOKI_BEHIND` says: another product's copy on the same point covers it, and
/// the system draws no window that is covered.
fn corner() -> NSPoint {
    let up = std::env::var("TOKI_BEHIND").ok().and_then(|n| n.parse::<f64>().ok()).unwrap_or(1.).clamp(1., 40.);
    let screens = MainThreadMarker::new().map(NSScreen::screens);
    let far = screens.into_iter().flatten().map(|s| s.frame()).max_by(|a, b| (a.origin.x + a.size.width).total_cmp(&(b.origin.x + b.size.width)));
    far.map_or(NSPoint::new(0., up), |f| NSPoint::new(f.origin.x + f.size.width - 1., f.origin.y + up))
}

/// The system's own class under gpui's. Asked by kind: a window that is
/// watched has a class of the runtime's over gpui's.
fn super_of(this: &NSWindow) -> &'static AnyClass {
    if this.isKindOfClass(NSPanel::class()) { NSPanel::class() } else { NSWindow::class() }
}

/// The window's top left put aside, where it was asked to be noted.
fn put(this: &NSWindow, asked: NSPoint) {
    ASKED.with_borrow_mut(|a| a.insert(this as *const NSWindow as usize, asked));
    // SAFETY: AppKit's own method, with its own argument, on a live window.
    unsafe { msg_send![super(this, super_of(this)), setFrameTopLeftPoint: corner()] }
}

/// Before a window is first ordered in: from where it was made, aside.
fn first(this: &NSWindow) {
    this.setIgnoresMouseEvents(true);
    if !ASKED.with_borrow(|a| a.contains_key(&(this as *const NSWindow as usize))) {
        let f = this.frame();
        put(this, NSPoint::new(f.origin.x, f.origin.y + f.size.height));
    }
}

extern "C-unwind" fn no(_: &AnyObject, _: Sel) -> Bool {
    Bool::NO
}

extern "C-unwind" fn in_front(this: &NSWindow, _: Sel, sender: *mut AnyObject) {
    first(this);
    // SAFETY: as `put`. Never made key, whichever of the two was asked.
    unsafe { msg_send![super(this, super_of(this)), orderFront: sender] }
}

extern "C-unwind" fn top_left(this: &NSWindow, _: Sel, to: NSPoint) {
    put(this, to);
}

extern "C-unwind" fn frame(this: &NSWindow, _: Sel, to: NSRect, display: Bool) {
    let at = corner();
    ASKED.with_borrow_mut(|a| a.insert(this as *const NSWindow as usize, NSPoint::new(to.origin.x, to.origin.y + to.size.height)));
    let to = NSRect::new(NSPoint::new(at.x, at.y - to.size.height), to.size);
    // SAFETY: as `put`.
    unsafe { msg_send![super(this, super_of(this)), setFrame: to, display: display] }
}

/// The system keeps a window's title under the menu bar; one aside stays.
extern "C-unwind" fn as_it_is(_: &NSWindow, _: Sel, to: NSRect, _: *mut AnyObject) -> NSRect {
    to
}

extern "C-unwind" fn close(this: &NSWindow, _: Sel) {
    ASKED.with_borrow_mut(|a| a.remove(&(this as *const NSWindow as usize)));
    // SAFETY: as `put`.
    unsafe { msg_send![super(this, super_of(this)), close] }
}

extern "C-unwind" fn stay(_: &AnyObject, _: Sel) {}
extern "C-unwind" fn stay_over(_: &AnyObject, _: Sel, _: Bool) {}

/// The rule put in place, before the first window.
pub fn hold(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    let replace = |class: &AnyClass, what: Sel, with: Imp, types: &CStr| {
        // SAFETY: each `with` has the arguments and the answer its selector's
        // method has, which `types` says.
        unsafe { class_replaceMethod((class as *const AnyClass).cast_mut(), what, with, types.as_ptr()) };
    };
    // SAFETY: a function's pointer as the runtime keeps one; it is called with
    // the arguments it is written with.
    macro_rules! imp {
        ($f:expr, $t:ty) => {
            unsafe { std::mem::transmute::<$t, Imp>($f) }
        };
    }
    let app: &AnyObject = app.as_ref();
    replace(app.class(), sel!(activate), imp!(stay, extern "C-unwind" fn(&AnyObject, Sel)), c"v@:");
    replace(app.class(), sel!(activateIgnoringOtherApps:), imp!(stay_over, extern "C-unwind" fn(&AnyObject, Sel, Bool)), c"v@:B");
    for name in [c"GPUIWindow", c"GPUIPanel"] {
        let class = AnyClass::get(name).expect("gpui's windows are of this class");
        for what in [sel!(canBecomeKeyWindow), sel!(canBecomeMainWindow)] {
            replace(class, what, imp!(no, extern "C-unwind" fn(&AnyObject, Sel) -> Bool), c"B@:");
        }
        for what in [sel!(orderFront:), sel!(makeKeyAndOrderFront:)] {
            replace(class, what, imp!(in_front, extern "C-unwind" fn(&NSWindow, Sel, *mut AnyObject)), c"v@:@");
        }
        replace(class, sel!(close), imp!(close, extern "C-unwind" fn(&NSWindow, Sel)), c"v@:");
        // The frames' types as the class they come from has them.
        let types = |what: Sel| {
            let base = if name == c"GPUIPanel" { NSPanel::class() } else { NSWindow::class() };
            let method = base.instance_method(what).expect("AppKit has it");
            // SAFETY: the runtime's own words for a method there is.
            unsafe { CStr::from_ptr(objc2::ffi::method_getTypeEncoding(method)) }
        };
        replace(class, sel!(setFrameTopLeftPoint:), imp!(top_left, extern "C-unwind" fn(&NSWindow, Sel, NSPoint)), types(sel!(setFrameTopLeftPoint:)));
        replace(class, sel!(setFrame:display:), imp!(frame, extern "C-unwind" fn(&NSWindow, Sel, NSRect, Bool)), types(sel!(setFrame:display:)));
        replace(class, sel!(constrainFrameRect:toScreen:), imp!(as_it_is, extern "C-unwind" fn(&NSWindow, Sel, NSRect, *mut AnyObject) -> NSRect), types(sel!(constrainFrameRect:toScreen:)));
    }
}

/// Where a window's top left was asked to be, from the top left of the first
/// screen: what opens beside it is laid out as if it stood there.
pub fn asked(window: &NSWindow, mtm: MainThreadMarker) -> Option<(f32, f32)> {
    let at = ASKED.with_borrow(|a| a.get(&(window as *const NSWindow as usize)).copied())?;
    let NSSize { height, .. } = NSScreen::screens(mtm).firstObject()?.frame().size;
    Some((at.x as f32, (height - at.y) as f32))
}
