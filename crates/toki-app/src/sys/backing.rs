//! What is under one of Toki's windows over the desktop, behind all gpui
//! draws: the system's blur of whatever the window stands over, cut to the
//! window's shape, the card's ground over that with a hairline for its
//! edge, and the shadow round the shape.
//!
//! gpui's own blur fills a window whole, and here the window is larger
//! than its shape. Its shadow is drawn under what casts it too, and would
//! show through a ground that lets the desktop through; this one is cut
//! out where the shape is.
//!
//! The ground is here because gpui adds the alpha of what it lays on
//! something half clear to the alpha that is there: a pale wash drawn on
//! such a ground by gpui came out gray. On nothing at all it is right. It
//! also keeps the edge, the blur and the shadow in step as a card grows.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly as _};
use objc2_app_kit::{NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSAutoresizingMaskOptions, NSColor, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath};
use objc2_quartz_core::{kCAFillRuleEvenOdd, CAGradientLayer, CALayer, CAShapeLayer, CATransaction};

use crate::bubble::Piece;

/// What was last laid, so a frame that changes nothing asks nothing.
#[derive(Clone, Copy, PartialEq)]
pub struct Laid {
    pub bubble: crate::bubble::Bubble,
    /// The window's own size once it has the shape's.
    pub size: (f32, f32),
    pub dark: bool,
    pub glass: bool,
    pub ground: gpui::Hsla,
    pub edge: gpui::Hsla,
}

pub struct Backing {
    shade: Retained<NSView>,
    /// A soft wide shadow a little under the shape, and a close one that
    /// holds its edge, each cut out where the shape is.
    shadows: [(Retained<CALayer>, Retained<CAShapeLayer>); 2],
    /// What of the shadows is let through: all of them but beyond the
    /// arrow, where the window ends close to the shape and the shadow,
    /// cut at its edge, stood on what is under it as a band. There they
    /// fade to nothing at the window's edge.
    shown: Retained<CALayer>,
    whole: Retained<CALayer>,
    fade: Retained<CAGradientLayer>,
    blur: Retained<NSVisualEffectView>,
    cut: Retained<CAShapeLayer>,
    face: Retained<NSView>,
    ground: Retained<CAShapeLayer>,
    edge: Retained<CAShapeLayer>,
    laid: RefCell<Option<Laid>>,
}

impl Backing {
    /// Laid under gpui's view in a window just opened.
    pub fn new(window: &gpui::Window) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let content = super::ns_view(window)?.window()?.contentView()?;
        let keep_top = NSAutoresizingMaskOptions::ViewMinYMargin;
        let shade = NSView::initWithFrame(NSView::alloc(mtm), CGRect::ZERO);
        shade.setLayer(Some(&CALayer::new()));
        shade.setWantsLayer(true);
        shade.setAutoresizingMask(keep_top);
        let face = NSView::initWithFrame(NSView::alloc(mtm), CGRect::ZERO);
        face.setLayer(Some(&CALayer::new()));
        face.setWantsLayer(true);
        face.setAutoresizingMask(keep_top);
        let (ground, edge) = (CAShapeLayer::new(), CAShapeLayer::new());
        edge.setFillColor(None);
        edge.setLineWidth(1.);
        if let Some(root) = face.layer() {
            root.addSublayer(&ground);
            root.addSublayer(&edge);
        }
        let shadows = [0, 1].map(|_| {
            let (layer, out) = (CALayer::new(), CAShapeLayer::new());
            layer.setShadowColor(Some(&NSColor::blackColor().CGColor()));
            out.setFillRule(unsafe { kCAFillRuleEvenOdd });
            unsafe { layer.setMask(Some(&out)) };
            if let Some(root) = shade.layer() {
                root.addSublayer(&layer);
            }
            (layer, out)
        });
        let (shown, whole, fade) = (CALayer::new(), CALayer::new(), CAGradientLayer::new());
        let (opaque, clear) = (CGColor::new_srgb(0., 0., 0., 1.), CGColor::new_srgb(0., 0., 0., 0.));
        whole.setBackgroundColor(Some(&opaque));
        shown.addSublayer(&whole);
        shown.addSublayer(&fade);
        // A color is the object the system bridges it to.
        let object = |c: &CFRetained<CGColor>| unsafe { &*(CFRetained::as_ptr(c).as_ptr() as *const objc2::runtime::AnyObject) };
        unsafe { fade.setColors(Some(&objc2_foundation::NSArray::from_slice(&[object(&opaque), object(&clear)]))) };
        if let Some(root) = shade.layer() {
            unsafe { root.setMask(Some(&shown)) };
        }
        let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), CGRect::ZERO);
        blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        blur.setMaterial(NSVisualEffectMaterial::Popover);
        // Lit whether or not the window has the keyboard: a pinned calendar
        // beside another app does not turn gray.
        blur.setState(NSVisualEffectState::Active);
        blur.setWantsLayer(true);
        blur.setAutoresizingMask(keep_top);
        let cut = CAShapeLayer::new();
        if let Some(layer) = blur.layer() {
            unsafe { layer.setMask(Some(&cut)) };
        }
        content.addSubview_positioned_relativeTo(&face, NSWindowOrderingMode::Below, None);
        content.addSubview_positioned_relativeTo(&blur, NSWindowOrderingMode::Below, None);
        content.addSubview_positioned_relativeTo(&shade, NSWindowOrderingMode::Below, None);
        Some(Self { shade, shadows, shown, whole, fade, blur, cut, face, ground, edge, laid: RefCell::new(None) })
    }

    /// The shape as it is now.
    pub fn lay(&self, now: Laid) {
        if self.laid.replace(Some(now)) == Some(now) {
            return;
        }
        // From the window's top, which stays where it is as the window
        // takes its new height a moment later.
        let Some(content) = (unsafe { self.blur.superview() }) else { return };
        let (w, h) = (f64::from(now.size.0), f64::from(now.size.1));
        let frame = CGRect { origin: CGPoint { x: 0., y: content.bounds().size.height - h }, size: CGSize { width: w, height: h } };
        let bounds = CGRect { origin: CGPoint::ZERO, size: frame.size };
        let outline = now.bubble.outline();
        let shape = path(&outline, h, None);
        let round = path(&outline, h, Some(bounds));
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.shade.setFrame(frame);
        for ((layer, out), (dark, light, y, radius)) in self.shadows.iter().zip([(0.40, 0.15, 7., 12.), (0.28, 0.08, 1., 1.6)]) {
            layer.setFrame(bounds);
            out.setFrame(bounds);
            layer.setShadowPath(Some(&shape));
            layer.setShadowOpacity(if now.dark { dark } else { light });
            layer.setShadowOffset(CGSize { width: 0., height: -y });
            layer.setShadowRadius(radius);
            out.setPath(Some(&round));
        }
        // The fade runs from the shape's side to the window's edge beyond
        // the arrow; a card under the menu bar has room all round.
        let b = now.bubble;
        let (shape_left, shape_right) = (f64::from(b.x), f64::from(b.x + b.w));
        let (kept, faded, from_left) = match b.side {
            crate::bubble::Side::Left => (CGRect { origin: CGPoint { x: shape_left, y: 0. }, size: CGSize { width: w - shape_left, height: h } }, CGRect { origin: CGPoint::ZERO, size: CGSize { width: shape_left, height: h } }, false),
            crate::bubble::Side::Right => (CGRect { origin: CGPoint::ZERO, size: CGSize { width: shape_right, height: h } }, CGRect { origin: CGPoint { x: shape_right, y: 0. }, size: CGSize { width: w - shape_right, height: h } }, true),
            crate::bubble::Side::Top => (bounds, CGRect::ZERO, true),
        };
        self.shown.setFrame(bounds);
        self.whole.setFrame(kept);
        self.fade.setFrame(faded);
        // Opaque at the shape, clear at the window's edge.
        let (start, end) = if from_left { (0., 1.) } else { (1., 0.) };
        self.fade.setStartPoint(CGPoint { x: start, y: 0.5 });
        self.fade.setEndPoint(CGPoint { x: end, y: 0.5 });
        self.face.setFrame(frame);
        // Drawn as finely as the screen: a layer made by hand is one point
        // a pixel until told.
        let scale = content.window().map_or(2., |w| w.backingScaleFactor());
        self.ground.setFrame(bounds);
        self.ground.setContentsScale(scale);
        self.ground.setPath(Some(&shape));
        self.ground.setFillColor(Some(&color(now.ground)));
        self.edge.setFrame(bounds);
        self.edge.setContentsScale(scale);
        self.edge.setPath(Some(&path(&now.bubble.within(0.5).outline(), h, None)));
        self.edge.setStrokeColor(Some(&color(now.edge)));
        self.blur.setHidden(!now.glass);
        if now.glass {
            self.blur.setFrame(frame);
            self.cut.setFrame(bounds);
            self.cut.setPath(Some(&shape));
            let name = if now.dark { unsafe { NSAppearanceNameDarkAqua } } else { unsafe { NSAppearanceNameAqua } };
            self.blur.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
        }
        CATransaction::commit();
    }
}

fn color(c: gpui::Hsla) -> CFRetained<CGColor> {
    let c = c.to_rgb();
    CGColor::new_srgb(c.r.into(), c.g.into(), c.b.into(), c.a.into())
}

/// The outline as the system draws one, from the foot up, with a box round
/// it when what is wanted is all but the shape.
fn path(outline: &[Piece], h: f64, round: Option<CGRect>) -> CFRetained<CGMutablePath> {
    let p = CGMutablePath::new();
    let at = |(x, y): (f32, f32)| (f64::from(x), h - f64::from(y));
    unsafe {
        if let Some(r) = round {
            CGMutablePath::add_rect(Some(&p), std::ptr::null(), r);
        }
        for piece in outline {
            match *piece {
                Piece::Move(to) => {
                    let (x, y) = at(to);
                    CGMutablePath::move_to_point(Some(&p), std::ptr::null(), x, y);
                }
                Piece::Line(to) => {
                    let (x, y) = at(to);
                    CGMutablePath::add_line_to_point(Some(&p), std::ptr::null(), x, y);
                }
                Piece::Curve(a, b, to) => {
                    let ((ax, ay), (bx, by), (x, y)) = (at(a), at(b), at(to));
                    CGMutablePath::add_curve_to_point(Some(&p), std::ptr::null(), ax, ay, bx, by, x, y);
                }
            }
        }
    }
    CGMutablePath::close_subpath(Some(&p));
    p
}
