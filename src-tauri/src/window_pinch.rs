//! Two fingers spread on a touchpad, on Windows: WebView2 keeps the gesture for itself, and the page
//! hears nothing of it, unless it is allowed (`wry` allows it only with the browser's own zoom, which
//! Ctrl and the wheel would then drive too). Allowed, it reaches the page as many small turns of a
//! wheel held with Ctrl, which `src/pinch.ts` reads, and keeps from making the whole window larger.

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings5;
use windows::core::Interface as _;

/// Lets the page hear the gesture. An older WebView2 that does not know of it is left as it is: the
/// gesture does nothing there, as before.
pub fn let_through(window: &WebviewWindow) {
    let _ = window.with_webview(|webview| {
        // SAFETY: on the thread of the window, as `with_webview` runs it.
        let _ = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.Settings())
                .and_then(|settings| settings.cast::<ICoreWebView2Settings5>())
                .and_then(|settings| settings.SetIsPinchZoomEnabled(true))
        };
    });
}
