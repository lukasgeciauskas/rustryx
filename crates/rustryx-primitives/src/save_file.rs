//! Saving bytes the user takes away: an export, a report, a log. Natively the platform's
//! save dialog asks where (GPUI's `prompt_for_new_path`), suggesting the file's name in the
//! Downloads folder, and the bytes are written there off the main thread. In a browser there
//! is no dialog to ask: the bytes become a `Blob` and an anchor with a `download` attribute
//! hands them to the browser's own download, under the suggested name.
//!
//! ```no_run
//! # use gpui::App;
//! # use rustryx_primitives::save_file::{SaveFile, Saved, save_file};
//! # fn export(markdown: String, cx: &mut App) {
//! let task = save_file(SaveFile::new("review.md", "text/markdown", markdown.into_bytes()), cx);
//! cx.spawn(async move |_| match task.await {
//!     Ok(Saved::File(path)) => println!("saved to {}", path.display()),
//!     Ok(Saved::Downloaded) => println!("the browser is downloading it"),
//!     Ok(Saved::Cancelled) => {}
//!     Err(error) => eprintln!("not saved: {error}"),
//! })
//! .detach();
//! # }
//! ```

use std::path::PathBuf;

use gpui::{App, Task};

/// What to save: the bytes, the name to suggest and the media type (`text/csv`,
/// `application/pdf`), which a browser's download records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFile {
    /// The suggested file name; characters no file system takes become `-`.
    pub name: String,
    /// The media type.
    pub mime: String,
    /// The file's contents.
    pub bytes: Vec<u8>,
    /// Where a native dialog starts: the Downloads folder (else home) when `None`.
    pub directory: Option<PathBuf>,
}

impl SaveFile {
    /// A file named `name` of type `mime` holding `bytes`.
    pub fn new(
        name: impl Into<String>,
        mime: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> Self {
        SaveFile {
            name: name.into(),
            mime: mime.into(),
            bytes: bytes.into(),
            directory: None,
        }
    }

    /// Where a native save dialog starts.
    #[must_use]
    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }
}

/// How a save ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    /// Written natively, to this path.
    File(PathBuf),
    /// Handed to the browser's download.
    Downloaded,
    /// The user closed the dialog without choosing a place.
    Cancelled,
}

/// Why a save failed.
#[derive(Debug)]
pub enum SaveError {
    /// The platform's save dialog could not open.
    Dialog(String),
    /// The chosen file could not be written.
    Write(std::io::Error),
    /// The browser refused the download.
    Browser(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Dialog(why) => write!(f, "the save dialog didn't open: {why}"),
            SaveError::Write(error) => write!(f, "the file couldn't be written: {error}"),
            SaveError::Browser(why) => write!(f, "the browser refused the download: {why}"),
        }
    }
}

impl std::error::Error for SaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SaveError::Write(error) => Some(error),
            _ => None,
        }
    }
}

/// Saves `file`: natively through the save dialog and a write, in a browser as a download.
/// The task ends with where it went, or that the user cancelled.
pub fn save_file(file: SaveFile, cx: &mut App) -> Task<Result<Saved, SaveError>> {
    #[cfg(target_family = "wasm")]
    {
        let _ = cx;
        Task::ready(web::download(&file).map(|()| Saved::Downloaded))
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let directory = file.directory.clone().unwrap_or_else(default_directory);
        let name = sanitize_file_name(&file.name);
        let answer = cx.prompt_for_new_path(&directory, Some(&name));
        let bytes = file.bytes;
        let background = cx.background_executor().clone();
        cx.spawn(async move |_| {
            let path = match answer.await {
                Ok(Ok(Some(path))) => path,
                // A dialog closed without a choice, or dropped unanswered.
                Ok(Ok(None)) | Err(_) => return Ok(Saved::Cancelled),
                Ok(Err(error)) => return Err(SaveError::Dialog(format!("{error:#}"))),
            };
            background
                .spawn(async move {
                    std::fs::write(&path, &bytes)
                        .map(|()| Saved::File(path))
                        .map_err(SaveError::Write)
                })
                .await
        })
    }
}

/// The name with the characters Windows, macOS or Linux refuse in a file name (path
/// separators, `: * ? " < > |` and control characters) replaced by `-`, without the
/// trailing dots and spaces Windows drops, and `download` for a name left empty.
pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if cleaned.is_empty() || cleaned.chars().all(|c| c == '.') {
        "download".to_string()
    } else {
        cleaned
    }
}

/// Where a native save dialog starts: the Downloads folder in the user's home when there is
/// one, else the home folder, else the working directory.
#[cfg(not(target_family = "wasm"))]
pub fn default_directory() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|home| home.is_dir());
    match home {
        Some(home) if home.join("Downloads").is_dir() => home.join("Downloads"),
        Some(home) => home,
        None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    }
}

#[cfg(target_family = "wasm")]
mod web {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    use super::{SaveError, SaveFile, sanitize_file_name};

    fn refused(what: &str, error: wasm_bindgen::JsValue) -> SaveError {
        SaveError::Browser(format!("{what}: {error:?}"))
    }

    /// Hands the bytes to the browser's download through a hidden `<a download>`.
    pub(super) fn download(file: &SaveFile) -> Result<(), SaveError> {
        let window = web_sys::window().ok_or_else(|| SaveError::Browser("no window".into()))?;
        let document = window
            .document()
            .ok_or_else(|| SaveError::Browser("no document".into()))?;
        let body = document
            .body()
            .ok_or_else(|| SaveError::Browser("no body".into()))?;
        let bytes = js_sys::Uint8Array::from(file.bytes.as_slice());
        let parts = js_sys::Array::of1(&bytes);
        let options = web_sys::BlobPropertyBag::new();
        options.set_type(&file.mime);
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
            .map_err(|e| refused("Blob", e))?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)
            .map_err(|e| refused("createObjectURL", e))?;
        let anchor: web_sys::HtmlAnchorElement = document
            .create_element("a")
            .map_err(|e| refused("createElement", e))?
            .dyn_into()
            .map_err(|_| SaveError::Browser("not an anchor".into()))?;
        anchor.set_href(&url);
        anchor.set_download(&sanitize_file_name(&file.name));
        anchor.style().set_property("display", "none").ok();
        body.append_child(&anchor)
            .map_err(|e| refused("appendChild", e))?;
        anchor.click();
        anchor.remove();
        // The download reads the object URL after this turn of the event loop; release it a
        // minute later.
        let release = Closure::once_into_js(move || {
            web_sys::Url::revoke_object_url(&url).ok();
        });
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(release.unchecked_ref(), 60_000)
            .ok();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_what_file_systems_refuse() {
        assert_eq!(
            sanitize_file_name("AI review: FTMO/01.md"),
            "AI review- FTMO-01.md"
        );
        assert_eq!(sanitize_file_name("a\\b*c?d\"e<f>g|h"), "a-b-c-d-e-f-g-h");
        assert_eq!(sanitize_file_name("report. "), "report");
        assert_eq!(sanitize_file_name("  "), "download");
        assert_eq!(sanitize_file_name(".."), "download");
        assert_eq!(sanitize_file_name("line\nbreak.txt"), "line-break.txt");
        assert_eq!(sanitize_file_name("Équité 2026.csv"), "Équité 2026.csv");
    }

    #[test]
    fn the_dialog_starts_in_a_folder_that_exists() {
        assert!(default_directory().is_dir());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustryx-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[gpui::test]
    async fn writes_the_bytes_where_the_dialog_points(cx: &mut gpui::TestAppContext) {
        let target = scratch("review.md");
        let task = cx.update(|cx| {
            save_file(
                SaveFile::new(
                    "AI review: FTMO/01.md",
                    "text/markdown",
                    b"# Review\n".to_vec(),
                )
                .directory(std::env::temp_dir()),
                cx,
            )
        });
        cx.run_until_parked();
        assert!(cx.did_prompt_for_new_path());
        let chosen = target.clone();
        cx.simulate_new_path_selection(move |directory| {
            assert_eq!(
                directory,
                std::env::temp_dir(),
                "the dialog starts where asked"
            );
            Some(chosen)
        });
        let saved = task.await.expect("saved");
        assert_eq!(saved, Saved::File(target.clone()));
        assert_eq!(std::fs::read(&target).unwrap(), b"# Review\n");
        std::fs::remove_file(target).ok();
    }

    #[gpui::test]
    async fn a_closed_dialog_writes_nothing(cx: &mut gpui::TestAppContext) {
        let task =
            cx.update(|cx| save_file(SaveFile::new("log.txt", "text/plain", b"x".to_vec()), cx));
        cx.run_until_parked();
        cx.simulate_new_path_selection(|_| None);
        assert_eq!(task.await.expect("no error"), Saved::Cancelled);
    }

    #[test]
    fn errors_say_what_failed() {
        let error = SaveError::Write(std::io::Error::other("disk full"));
        assert_eq!(error.to_string(), "the file couldn't be written: disk full");
        assert!(std::error::Error::source(&error).is_some());
    }
}
