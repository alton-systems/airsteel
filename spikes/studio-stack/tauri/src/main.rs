// SPDX-License-Identifier: GPL-3.0-or-later
//! The front end is ../electron's, built, inside a WebKitGTK window.

use std::ffi::CStr;

use tauri::Manager;
use tauri::webview::PlatformWebview;
use webkit2gtk::WebViewExt;
use webkit2gtk::glib::translate::ToGlibPtr;
use webkit2gtk_sys::{
    webkit_feature_get_identifier, webkit_feature_list_get, webkit_feature_list_get_length,
    webkit_feature_list_unref, webkit_settings_get_all_features,
    webkit_settings_set_feature_enabled,
};

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            if std::env::var_os("SPIKE_FULL_RATE").is_some() {
                let window = app.get_webview_window("main").ok_or("no window")?;
                window.with_webview(full_rate)?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the window opens");
}

/// WebKit draws at about 60 frames a second, whatever the screen's rate, unless
/// told otherwise. Neither Tauri nor the webkit2gtk crate has a way to: only C.
fn full_rate(webview: PlatformWebview) {
    let settings = webview.inner().settings().expect("a web view has settings");
    // SAFETY: the list is ours until the unref, and its features live as long;
    // `settings` outlives the calls, which are made on GTK's thread.
    unsafe {
        let features = webkit_settings_get_all_features();
        for i in 0..webkit_feature_list_get_length(features) {
            let feature = webkit_feature_list_get(features, i);
            let id = CStr::from_ptr(webkit_feature_get_identifier(feature));
            // With "Enabled" after it or not, by the version.
            if id
                .to_bytes()
                .starts_with(b"PreferPageRenderingUpdatesNear60FPS")
            {
                webkit_settings_set_feature_enabled(settings.to_glib_none().0, feature, 0);
                eprintln!("full rate on");
            }
        }
        eprintln!("{} features", webkit_feature_list_get_length(features));
        webkit_feature_list_unref(features);
    }
}
