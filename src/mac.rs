//! The macOS side: displays and wallpaper, through AppKit.

use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_foundation::{NSRect, NSString, NSURL};

use crate::logic::Rect;

/// What notchbar needs to know about one display.
#[derive(Debug, Clone)]
pub struct Display {
    pub name: String,
    pub frame: Rect,
    pub visible: Rect,
    pub scale: f64,
    /// Index into `NSScreen.screens`, used to find the screen again.
    index: usize,
}

fn rect(r: NSRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

/// All connected displays, in `NSScreen.screens` order (the main display first).
pub fn displays(mtm: MainThreadMarker) -> Vec<Display> {
    NSScreen::screens(mtm)
        .iter()
        .enumerate()
        .map(|(index, s)| Display {
            name: s.localizedName().to_string(),
            frame: rect(s.frame()),
            visible: rect(s.visibleFrame()),
            scale: s.backingScaleFactor(),
            index,
        })
        .collect()
}

fn screen_for(mtm: MainThreadMarker, d: &Display) -> Result<objc2::rc::Retained<NSScreen>> {
    let screens = NSScreen::screens(mtm);
    let s = screens
        .iter()
        .nth(d.index)
        .ok_or_else(|| anyhow!("display '{}' is no longer connected", d.name))?;
    if s.localizedName().to_string() != d.name {
        bail!("display list changed while running ('{}')", d.name);
    }
    Ok(s)
}

fn url_path(url: &NSURL) -> Option<PathBuf> {
    url.path().map(|p| PathBuf::from(p.to_string()))
}

/// Current wallpaper file of the main display.
pub fn current_wallpaper(mtm: MainThreadMarker) -> Result<PathBuf> {
    let screen = NSScreen::mainScreen(mtm).ok_or_else(|| anyhow!("no main display found"))?;
    let url = NSWorkspace::sharedWorkspace()
        .desktopImageURLForScreen(&screen)
        .ok_or_else(|| anyhow!("macOS reported no wallpaper for the main display"))?;
    url_path(&url).ok_or_else(|| anyhow!("current wallpaper is not a file URL"))
}

fn wallpaper_of(mtm: MainThreadMarker, d: &Display) -> Option<PathBuf> {
    let screen = screen_for(mtm, d).ok()?;
    let url = NSWorkspace::sharedWorkspace().desktopImageURLForScreen(&screen)?;
    url_path(&url)
}

/// Set `image` as the wallpaper of display `d`, then read it back.
///
/// Rapid back to back sets have been seen to be dropped silently while the
/// call still reports success, so this checks the stored value and retries up
/// to 3 times.
pub fn set_wallpaper(mtm: MainThreadMarker, d: &Display, image: &Path) -> Result<()> {
    let ws = NSWorkspace::sharedWorkspace();
    let url = NSURL::fileURLWithPath(&NSString::from_str(&image.to_string_lossy()));
    let mut last = None;
    for _ in 0..3 {
        let screen = screen_for(mtm, d)?;
        // Keep whatever scaling options the display already uses.
        let options = ws.desktopImageOptionsForScreen(&screen).unwrap_or_default();
        // SAFETY: the options dictionary comes from AppKit itself (or is empty),
        // so its keys and values have the types this method expects.
        let res = unsafe { ws.setDesktopImageURL_forScreen_options_error(&url, &screen, &options) };
        if let Err(e) = res {
            last = Some(e.localizedDescription().to_string());
        }
        sleep(Duration::from_millis(1500));
        let got = wallpaper_of(mtm, d);
        if got.as_deref() == Some(image) {
            return Ok(());
        }
        if last.is_none() {
            last = Some(format!(
                "still {}",
                got.map(|p| p.display().to_string())
                    .unwrap_or_else(|| "unknown".into())
            ));
        }
    }
    bail!(
        "set did not stick on '{}' ({})",
        d.name,
        last.unwrap_or_default()
    )
}

/// Restart WallpaperAgent so it drops any cached render. Errors are ignored:
/// the agent may not be running.
pub fn restart_wallpaper_agent() -> bool {
    std::process::Command::new("/usr/bin/killall")
        .arg("WallpaperAgent")
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Flatten an image to PNG with the system `sips` tool. Used for HEIC/HEIF
/// (dynamic wallpapers hold several images and can decode as fully
/// transparent) and as a fallback for formats the image crate cannot read.
pub fn flatten_with_sips(src: &Path, out: &Path) -> Result<()> {
    let status = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(src)
        .arg("--out")
        .arg(out)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if !status.success() || !out.exists() {
        bail!("sips could not convert {}", src.display());
    }
    Ok(())
}
