//! Blurred desktop behind the window, as in Apple's own apps.

use eframe::CreationContext;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindowOrderingMode,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Places the blur behind the drawing area. Without it the window is only transparent.
pub fn install(cc: &CreationContext) {
    let (Some(main), Ok(handle)) = (MainThreadMarker::new(), cc.window_handle()) else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    // SAFETY: the handle belongs to the living window of `cc`, and this is the main thread.
    let content: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    // Inside the drawing area it would cover the picture, so it goes next to it, one step further back.
    let Some(frame) = (unsafe { content.superview() }) else { return };
    let blur = NSVisualEffectView::initWithFrame(main.alloc(), content.frame());
    blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
    blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    blur.setState(NSVisualEffectState::Active);
    blur.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
    frame.addSubview_positioned_relativeTo(&blur, NSWindowOrderingMode::Below, Some(content));
}
