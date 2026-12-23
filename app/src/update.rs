//! Updates from the project's GitHub releases. This is the only part of PC Clean that goes
//! online, and only when the user presses "Check for updates". The updater refuses any file
//! not signed with the project's private key (the public half is in `tauri.conf.json`).

use crate::{progress_sender, AppState, BusyGuard};
use gie_clean::report::human_size;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Error, UpdaterExt};

#[derive(Serialize)]
pub struct UpdateView {
    version: String,
    current: String,
    notes: String,
}

fn explain(e: Error) -> String {
    match e {
        Error::ReleaseNotFound => "No update to download right now. Try again later.".into(),
        Error::Reqwest(_) | Error::Network(_) => {
            "Could not check for updates. Check your internet connection and try again.".into()
        }
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => {
            "The downloaded file is not signed by PC Clean's maker, so it was not installed.".into()
        }
        e => format!("The update did not work ({e}). Nothing was changed."),
    }
}

/// Asks GitHub for the newest version. Returns it only if it is newer than this one.
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    st: State<'_, AppState>,
) -> Result<Option<UpdateView>, String> {
    let _busy = BusyGuard::take(&st.busy)?;
    *st.update.lock().unwrap() = None;
    let found = app
        .updater()
        .map_err(explain)?
        .check()
        .await
        .map_err(explain)?;
    let view = found.as_ref().map(|u| UpdateView {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().unwrap_or_default(),
    });
    *st.update.lock().unwrap() = found;
    Ok(view)
}

/// Downloads and checks the update found by `check_update`, then starts its installer. The
/// installer closes this window and opens the new version. Never runs during a scan or clean.
#[tauri::command]
pub async fn install_update(app: AppHandle, st: State<'_, AppState>) -> Result<(), String> {
    let _busy = BusyGuard::take(&st.busy)?;
    let update = st
        .update
        .lock()
        .unwrap()
        .take()
        .ok_or("Check for updates first.")?;
    let bytes = {
        let mut send = progress_sender(&app);
        let mut done = 0u64;
        update
            .download(
                move |chunk, total| {
                    done += chunk as u64;
                    send(&match total {
                        Some(t) => format!("{} of {}", human_size(done), human_size(t)),
                        None => human_size(done),
                    });
                },
                || {},
            )
            .await
            .map_err(explain)?
    };
    update.install(bytes).map_err(explain)
}
