//! The folder for the files the game reads and writes itself, unlike assets.

use std::path::PathBuf;

/// Next to the `assets` folder.
#[cfg(not(target_os = "android"))]
pub(crate) fn data_dir() -> PathBuf {
    bevy::asset::io::file::FileAssetReader::get_base_path()
}

/// The app's private folder: on Android the assets lie inside the APK, which is read-only.
#[cfg(target_os = "android")]
pub(crate) fn data_dir() -> PathBuf {
    bevy::android::ANDROID_APP
        .get()
        .and_then(|app| app.internal_data_path())
        .expect("bevy_main sets the app, and every app has a private folder")
}
