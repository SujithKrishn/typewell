//! Reads the current selection (by simulating copy) and replaces it (by simulating paste),
//! restoring the user's clipboard afterwards.

use crate::keys;
use anyhow::{anyhow, Result};
use arboard::{Clipboard, ImageData};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// What was on the user's clipboard, so we can put it back.
enum Saved {
    Text(String),
    Image(ImageData<'static>),
    Empty,
}

fn snapshot(cb: &mut Clipboard) -> Saved {
    if let Ok(t) = cb.get_text() {
        return Saved::Text(t);
    }
    if let Ok(img) = cb.get_image() {
        return Saved::Image(ImageData { width: img.width, height: img.height, bytes: img.bytes.into_owned().into() });
    }
    Saved::Empty
}

fn restore(cb: &mut Clipboard, saved: Saved) {
    match saved {
        Saved::Text(t) => { let _ = cb.set_text(t); }
        Saved::Image(i) => { let _ = cb.set_image(i); }
        Saved::Empty => { let _ = cb.clear(); }
    }
}

/// The hotkey is Ctrl+Alt+letter; wait until the user lets go so apps don't see Ctrl+Alt+Cmd+C.
fn wait_for_modifier_release() {
    let start = Instant::now();
    while keys::modifiers_held() && start.elapsed() < Duration::from_secs(1) {
        sleep(Duration::from_millis(20));
    }
}

/// Copies the current selection. Returns `None` if nothing was selected.
pub fn read_selection() -> Result<Option<String>> {
    let mut cb = Clipboard::new().map_err(|e| anyhow!("clipboard: {e}"))?;
    let saved = snapshot(&mut cb);

    // Put a unique marker on the clipboard so we can tell when the copy has really happened.
    let marker = format!("\u{1}typewell-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos());
    cb.set_text(marker.clone()).map_err(|e| anyhow!("clipboard: {e}"))?;

    wait_for_modifier_release();
    keys::copy()?;

    let mut text = None;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(600) {
        sleep(Duration::from_millis(20));
        if let Ok(t) = cb.get_text() {
            if t != marker {
                text = Some(t);
                break;
            }
        }
    }
    restore(&mut cb, saved);
    Ok(text.filter(|t| !t.trim().is_empty()))
}

/// Replaces the selection with `text` via paste, then restores the user's clipboard.
pub fn replace_selection(text: &str) -> Result<()> {
    let mut cb = Clipboard::new().map_err(|e| anyhow!("clipboard: {e}"))?;
    let saved = snapshot(&mut cb);
    cb.set_text(text.to_string()).map_err(|e| anyhow!("clipboard: {e}"))?;

    wait_for_modifier_release();
    keys::paste()?;

    // Give the target app time to consume the paste (slow Electron apps can take a while).
    sleep(Duration::from_millis(800));
    // Don't clobber the clipboard if something else wrote to it in the meantime.
    if cb.get_text().map(|t| t == text).unwrap_or(false) {
        restore(&mut cb, saved);
    }
    Ok(())
}
