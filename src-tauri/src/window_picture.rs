//! The window pictured by itself (`connector::picture`), on Windows: its own WebView2 is asked for
//! it by the protocol of its developer tools, from inside the program. No port is opened for that,
//! nobody else can ask, and nothing of the screen is read: neither another window nor what covers
//! this one.
//!
//! The page is laid out for the time of the picture as in a window of the size asked, whatever the
//! window's own size, its screen's scale and the interface's zoom, then given back its own size.
//! (`PrintWindow`, tried first, gives the window as it is: of its own size, at its screen's scale,
//! and nothing while it is minimized. See docs/CONNECTOR.md, "Tried, and not tried".)

use crate::connector::picture::{HEIGHT, WIDTH};
use crate::error::{AppError, AppResult};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};
use std::sync::mpsc;
use std::time::Duration;
use tauri::WebviewWindow;
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, CoTaskMemPWSTR};

/// How long the page may take to be laid out, or drawn.
const ANSWERS: Duration = Duration::from_secs(6);

fn failed(why: impl std::fmt::Display) -> AppError {
    AppError::new("internal", format!("the window's picture: {why}"))
}

/// Asks the window's WebView2, on its thread, and waits for its answer. Never on that thread.
fn ask(window: &WebviewWindow, method: &'static str, given: &Value) -> AppResult<Value> {
    let (says, said) = mpsc::channel::<Result<String, String>>();
    let given = given.to_string();
    window
        .with_webview(move |webview| {
            let answered = says.clone();
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
                let _ = answered.send(result.map(|()| answer).map_err(|e| format!("{method}: {e}")));
                Ok(())
            }));
            let (name, given) = (CoTaskMemPWSTR::from(method), CoTaskMemPWSTR::from(given.as_str()));
            // SAFETY: on the thread of the window, as `with_webview` runs it, with texts that live
            // until the call returns (it copies them).
            let asked = unsafe { webview.controller().CoreWebView2().and_then(|core| core.CallDevToolsProtocolMethod(*name.as_ref().as_pcwstr(), *given.as_ref().as_pcwstr(), &handler)) };
            if let Err(e) = asked {
                let _ = says.send(Err(format!("{method}: {e}")));
            }
        })
        .map_err(failed)?;
    let answer = said.recv_timeout(ANSWERS).map_err(|_| failed(format!("{method}: no answer")))?.map_err(failed)?;
    serde_json::from_str(&answer).map_err(failed)
}

/// A PNG of the page as it would be in a window of `WIDTH` by `HEIGHT`, the interface at its usual
/// size (`zoom`: the one it is shown at; 1 to have it pictured as large as it is shown).
pub fn take(window: &WebviewWindow, zoom: f64) -> AppResult<Vec<u8>> {
    let at_zoom = |length: u32| (f64::from(length) * zoom).round();
    ask(window, "Emulation.setDeviceMetricsOverride", &json!({ "width": at_zoom(WIDTH), "height": at_zoom(HEIGHT), "deviceScaleFactor": 1.0 / zoom, "mobile": false }))?;
    let taken = ask(window, "Page.captureScreenshot", &json!({ "format": "png" }));
    // (whatever came of it, the window has its own size again)
    ask(window, "Emulation.clearDeviceMetricsOverride", &json!({}))?;
    BASE64_STANDARD.decode(taken?["data"].as_str().unwrap_or_default()).map_err(failed)
}
