//! Sheets of marks (`print.rs`) made a PDF by Core Graphics, their words set
//! by AppKit in the system's face, and put through the system's printing
//! panel by PDFKit.

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::msg_send;
use objc2_app_kit::{NSBezierPath, NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext, NSLineBreakMode, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSPrintInfo, NSPrintOperation, NSPrintPanelOptions, NSStrikethroughStyleAttributeName, NSStringDrawing as _, NSTextAlignment};
use objc2_core_foundation::{CFMutableData, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGContext, CGDataConsumer, CGPDFContextClose, CGPDFContextCreate};
use objc2_foundation::{NSData, NSDictionary, NSMutableData, NSNumber, NSPoint, NSRect, NSSize, NSString};

use crate::print::{Align, Ink, Mark, Sheets};

#[link(name = "PDFKit", kind = "framework")]
unsafe extern "C" {}

/// The paper of the person's printer, upright, in points.
pub fn paper() -> (f32, f32) {
    let size = NSPrintInfo::sharedPrintInfo().paperSize();
    let (w, h) = (size.width.min(size.height) as f32, size.width.max(size.height) as f32);
    if w > 100. { (w, h) } else { (595., 842.) }
}

fn color(ink: Ink) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(ink[0].into(), ink[1].into(), ink[2].into(), 1.)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> NSRect {
    NSRect::new(NSPoint::new(x.into(), y.into()), NSSize::new(w.into(), h.into()))
}

fn draw(mark: &Mark) {
    match mark {
        Mark::Fill { x, y, w, h, r, ink } => {
            color(*ink).setFill();
            let r = f64::from(r.min(w / 2.).min(h / 2.));
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect(*x, *y, *w, *h), r, r).fill();
        }
        Mark::Ring { x, y, d, ink } => {
            color(*ink).setStroke();
            let path = NSBezierPath::bezierPathWithOvalInRect(rect(x + 0.5, y + 0.5, d - 1., d - 1.));
            path.setLineWidth(1.);
            path.stroke();
        }
        Mark::Words { x, y, w, size, bold, ink, align, struck, text } => {
            let font = if *bold { NSFont::boldSystemFontOfSize(f64::from(*size)) } else { NSFont::systemFontOfSize(f64::from(*size)) };
            let set = NSMutableParagraphStyle::new();
            set.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            set.setAlignment(match align {
                Align::Left => NSTextAlignment::Left,
                Align::Middle => NSTextAlignment::Center,
                Align::Right => NSTextAlignment::Right,
            });
            let ink = color(*ink);
            let line = NSNumber::new_i32(i32::from(*struck));
            // SAFETY: the keys are AppKit's own constants, each with the kind
            // of value it is for.
            unsafe {
                let values: [&AnyObject; 4] = [&font, &ink, &set, &line];
                let with = NSDictionary::from_slices(&[NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName, NSStrikethroughStyleAttributeName], &values);
                NSString::from_str(text).drawInRect_withAttributes(rect(*x, *y, w.max(1.), size * 1.45), Some(&with));
            }
        }
    }
}

/// The sheets as a PDF.
pub fn pdf(sheets: &Sheets) -> Option<Vec<u8>> {
    let data = NSMutableData::new();
    let size = CGSize { width: sheets.size.0.into(), height: sheets.size.1.into() };
    let page = CGRect { origin: CGPoint { x: 0., y: 0. }, size };
    // SAFETY: the one is the other to the system (toll-free bridged), and it
    // outlives the context that writes in it; the page's box is a value here.
    unsafe {
        let bridged = &*(Retained::as_ptr(&data) as *const CFMutableData);
        let consumer = CGDataConsumer::with_cf_data(Some(bridged))?;
        let context = CGPDFContextCreate(Some(&consumer), &page, None)?;
        for marks in &sheets.pages {
            CGContext::begin_page(Some(&context), &page);
            // From the top left down, as the marks are placed.
            CGContext::translate_ctm(Some(&context), 0., size.height);
            CGContext::scale_ctm(Some(&context), 1., -1.);
            NSGraphicsContext::saveGraphicsState_class();
            let drawing = NSGraphicsContext::graphicsContextWithCGContext_flipped(&context, true);
            NSGraphicsContext::setCurrentContext(Some(&drawing));
            marks.iter().for_each(draw);
            NSGraphicsContext::restoreGraphicsState_class();
            CGContext::end_page(Some(&context));
        }
        CGPDFContextClose(Some(&context));
    }
    Some(data.to_vec())
}

/// The sheets put through the system's printing, its panel over the window.
/// A script's copy writes them where `TOKI_PRINT` says and puts up nothing.
pub fn print(window: &gpui::Window, sheets: &Sheets) -> Result<(), String> {
    let bytes = pdf(sheets).ok_or("the page could not be made")?;
    if std::env::var_os("TOKI_GO").is_some() {
        return match std::env::var_os("TOKI_PRINT") {
            Some(to) => std::fs::write(to, bytes).map_err(|e| e.to_string()),
            None => {
                eprintln!("toki: prints {:?}, {} sheets of {:?}", sheets.name, sheets.pages.len(), sheets.size);
                Ok(())
            }
        };
    }
    /// PDFKit's `kPDFPrintPageScaleDownToFit`.
    const SCALE_DOWN: isize = 2;
    let class = AnyClass::get(c"PDFDocument").ok_or("this Mac has no PDFKit")?;
    let data = NSData::with_bytes(&bytes);
    // SAFETY: `PDFDocument`'s documented initializer, handed the bytes it
    // reads; it answers nil for what it cannot read.
    let document: Option<Retained<AnyObject>> = unsafe {
        let made: Allocated<AnyObject> = msg_send![class, alloc];
        msg_send![made, initWithData: &*data]
    };
    let document = document.ok_or("the page could not be read back")?;
    let shared = NSPrintInfo::sharedPrintInfo();
    // SAFETY: a copy, so the person's other printing keeps its own paper.
    let info: Retained<NSPrintInfo> = unsafe { msg_send![&*shared, copy] };
    info.setPaperSize(NSSize::new(sheets.size.0.into(), sheets.size.1.into()));
    for margin in [NSPrintInfo::setTopMargin, NSPrintInfo::setBottomMargin, NSPrintInfo::setLeftMargin, NSPrintInfo::setRightMargin] {
        margin(&info, 0.);
    }
    info.setHorizontallyCentered(true);
    info.setVerticallyCentered(true);
    // SAFETY: PDFKit's documented call, with its documented arguments.
    let operation: Option<Retained<NSPrintOperation>> = unsafe { msg_send![&*document, printOperationForPrintInfo: &*info, scalingMode: SCALE_DOWN, autoRotate: true] };
    let operation = operation.ok_or("the system would not print it")?;
    operation.setJobTitle(Some(&NSString::from_str(&sheets.name)));
    operation.setShowsPrintPanel(true);
    operation.setShowsProgressPanel(true);
    operation.printPanel().setOptions(NSPrintPanelOptions::ShowsCopies | NSPrintPanelOptions::ShowsPageRange | NSPrintPanelOptions::ShowsPaperSize | NSPrintPanelOptions::ShowsOrientation | NSPrintPanelOptions::ShowsScaling | NSPrintPanelOptions::ShowsPreview);
    match super::ns_view(window).and_then(|v| v.window()) {
        // SAFETY: no delegate and no selector: the sheet runs and closes by
        // itself, and AppKit holds the operation while it does.
        Some(native) => unsafe { operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(&native, None, None, std::ptr::null_mut()) },
        None => {
            operation.runOperation();
        }
    }
    Ok(())
}
