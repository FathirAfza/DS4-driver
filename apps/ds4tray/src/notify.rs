//! Windows toast notifications (FR-07, FR-14, US-6).

use std::thread;

use tauri_winrt_notification::Toast;

/// Shows a toast without blocking the caller. Failures are only logged: a
/// missing notification must never take the app down.
///
/// The toast carries the PowerShell app ID because the app has no installer yet
/// (M8); Windows therefore names PowerShell as the source.
pub fn toast(title: &str, body: &str) {
    let (title, body) = (title.to_owned(), body.to_owned());
    let spawned = thread::Builder::new()
        .name("ds4-toast".to_owned())
        .spawn(move || {
            let shown = Toast::new(Toast::POWERSHELL_APP_ID)
                .title(&title)
                .text1(&body)
                .show();
            if let Err(err) = shown {
                tracing::warn!("could not show a notification: {err}");
            }
        });
    if let Err(err) = spawned {
        tracing::warn!("could not start the notification thread: {err}");
    }
}
