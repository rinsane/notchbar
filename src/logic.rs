//! Pure logic with no macOS calls, so it can be unit tested.

use std::path::{Path, PathBuf};

/// A rectangle in AppKit screen coordinates (points, origin at bottom left).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// Y coordinate of the top edge.
    pub fn top(&self) -> f64 {
        self.y + self.h
    }
}

/// Height in points of the strip a display reserves at its top (the menu bar).
///
/// Each screen lives in one global coordinate space, so compare top edges:
/// `(frame.y + frame.h) - (visible.y + visible.h)`. The shorter
/// `frame.h - visible.h` also counts space reserved elsewhere (the Dock, or a
/// clipped bottom on a display placed below the main one) and is wrong for any
/// display not at origin (0, 0).
pub fn band_points(frame: Rect, visible: Rect) -> f64 {
    (frame.top() - visible.top()).max(0.0)
}

/// Convert points to whole device pixels.
pub fn to_px(points: f64, scale: f64) -> u32 {
    (points * scale).round().max(0.0) as u32
}

/// Source rectangle `(x, y, w, h)` in pixels to crop so the source fills a
/// `dst_w` x `dst_h` target at the same aspect ratio, centred. This matches
/// the macOS "Fill Screen" mode.
pub fn crop_rect(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> (u32, u32, u32, u32) {
    let (sw, sh) = (src_w as f64, src_h as f64);
    let target_ar = dst_w as f64 / dst_h as f64;
    let source_ar = sw / sh;
    if source_ar > target_ar {
        // Source is wider: keep full height, trim the sides.
        let cw = (sh * target_ar).round().clamp(1.0, sw) as u32;
        let cx = (src_w - cw) / 2;
        (cx, 0, cw, src_h)
    } else {
        // Source is taller (or equal): keep full width, trim top and bottom.
        let ch = (sw / target_ar).round().clamp(1.0, sh) as u32;
        let cy = (src_h - ch) / 2;
        (0, cy, src_w, ch)
    }
}

/// Lowercase, runs of anything outside `[a-z0-9]` become one `-`, no leading
/// or trailing `-`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    out
}

/// Base name for output files, built from the source file name.
///
/// Lowercase, spaces become `-`, and anything a previous run appended
/// (`-notchbar`, `-barNNN`, a display slug) is stripped so names never stack
/// when a generated file is used as the next source.
pub fn base_name(source: &Path, display_slugs: &[String]) -> String {
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut base = stem.to_lowercase().replace(' ', "-");

    if let Some(i) = base.find("-notchbar") {
        base.truncate(i);
    }
    if let Some(i) = find_bar_suffix(&base) {
        base.truncate(i);
    }
    loop {
        let before = base.len();
        for s in display_slugs.iter().filter(|s| !s.is_empty()) {
            let suffix = format!("-{s}");
            if base.ends_with(&suffix) && base.len() > suffix.len() {
                base.truncate(base.len() - suffix.len());
            }
        }
        if base.len() == before {
            break;
        }
    }
    if base.is_empty() {
        base = "wallpaper".to_string();
    }
    base
}

/// Byte index of the first `-bar` followed by a digit.
fn find_bar_suffix(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    s.match_indices("-bar")
        .map(|(i, _)| i)
        .find(|&i| bytes.get(i + 4).is_some_and(|b| b.is_ascii_digit()))
}

/// File name written for one display. The radius is part of the name only
/// when set, so a changed corner is always a new path (macOS caches by path).
pub fn output_file_name(base: &str, display_slug: &str, bar_px: u32, radius_px: u32) -> String {
    let corner = if radius_px > 0 {
        format!("-r{radius_px}")
    } else {
        String::new()
    };
    format!("{base}-{display_slug}-bar{bar_px}{corner}-notchbar.png")
}

/// One `--bar` argument.
#[derive(Debug, Clone, PartialEq)]
pub enum BarSpec {
    /// `--bar N`: height in points for displays that report no menu bar.
    Fallback(f64),
    /// `--bar pattern=N`: height for displays whose name contains `pattern`.
    Override(String, f64),
}

pub fn parse_bar(spec: &str) -> Result<BarSpec, String> {
    let num = |v: &str| -> Result<f64, String> {
        let n: f64 = v
            .trim()
            .parse()
            .map_err(|_| format!("bad --bar value '{spec}': '{v}' is not a number"))?;
        if !n.is_finite() || n < 0.0 {
            return Err(format!("bad --bar value '{spec}': must be 0 or more"));
        }
        Ok(n)
    };
    match spec.split_once('=') {
        Some((pattern, value)) => {
            let pattern = pattern.trim().to_lowercase();
            if pattern.is_empty() {
                return Err(format!("bad --bar value '{spec}': empty display pattern"));
            }
            Ok(BarSpec::Override(pattern, num(value)?))
        }
        None => Ok(BarSpec::Fallback(num(spec)?)),
    }
}

/// Resolved `--bar` settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BarSettings {
    pub fallback: f64,
    pub overrides: Vec<(String, f64)>,
}

impl BarSettings {
    pub fn from_specs(specs: &[String]) -> Result<Self, String> {
        let mut out = Self::default();
        for s in specs {
            match parse_bar(s)? {
                BarSpec::Fallback(n) => out.fallback = n,
                BarSpec::Override(p, n) => out.overrides.push((p, n)),
            }
        }
        Ok(out)
    }

    /// Band height in points to paint on a display.
    ///
    /// An override matching the display name (case-insensitive substring, first
    /// match wins) beats everything, even a measured menu bar. Otherwise the
    /// measured band is used, and the fallback only when nothing was measured.
    pub fn effective_band(&self, display_name: &str, measured: f64) -> f64 {
        let lname = display_name.to_lowercase();
        if let Some((_, v)) = self.overrides.iter().find(|(p, _)| lname.contains(p)) {
            return *v;
        }
        if measured > 0.0 {
            measured
        } else {
            self.fallback
        }
    }
}

/// Files in `existing` that end in `-notchbar.png` and are not in `keep`.
pub fn superseded(existing: &[PathBuf], keep: &[PathBuf]) -> Vec<PathBuf> {
    existing
        .iter()
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().ends_with("-notchbar.png"))
                .unwrap_or(false)
        })
        .filter(|p| !keep.contains(p))
        .cloned()
        .collect()
}

/// True for file extensions that need flattening before decoding.
pub fn needs_flatten(path: &Path) -> bool {
    matches!(
        path.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .as_deref(),
        Some("heic") | Some("heif")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_main_display_with_menu_bar() {
        let frame = Rect::new(0.0, 0.0, 1470.0, 956.0);
        let visible = Rect::new(0.0, 0.0, 1470.0, 923.0);
        assert_eq!(band_points(frame, visible), 33.0);
    }

    #[test]
    fn band_ignores_dock_at_bottom() {
        let frame = Rect::new(0.0, 0.0, 1470.0, 956.0);
        let visible = Rect::new(0.0, 70.0, 1470.0, 853.0);
        assert_eq!(band_points(frame, visible), 33.0);
    }

    #[test]
    fn band_offset_display_below_main_is_not_360() {
        // A secondary display placed 360 pt lower than the main one. Its
        // visible frame is reported clipped at the bottom, so the naive
        // frame.h - visible.h gives 360. The real top band is 0.
        let frame = Rect::new(1470.0, -360.0, 2560.0, 1440.0);
        let visible = Rect::new(1470.0, 0.0, 2560.0, 1080.0);
        assert_eq!(frame.h - visible.h, 360.0);
        assert_eq!(band_points(frame, visible), 0.0);
    }

    #[test]
    fn band_offset_display_with_its_own_menu_bar() {
        let frame = Rect::new(1470.0, -360.0, 2560.0, 1440.0);
        let visible = Rect::new(1470.0, 0.0, 2560.0, 1055.0);
        assert_eq!(band_points(frame, visible), 25.0);
    }

    #[test]
    fn band_never_negative() {
        let frame = Rect::new(0.0, 0.0, 100.0, 100.0);
        let visible = Rect::new(0.0, 0.0, 100.0, 120.0);
        assert_eq!(band_points(frame, visible), 0.0);
    }

    #[test]
    fn px_rounds() {
        assert_eq!(to_px(33.0, 2.0), 66);
        assert_eq!(to_px(24.5, 1.0), 25);
        assert_eq!(to_px(1470.0, 2.0), 2940);
    }

    #[test]
    fn crop_wider_source_trims_sides() {
        // 5120x2880 (16:9) into 2940x1912 (about 1.54:1)
        let (x, y, w, h) = crop_rect(5120, 2880, 2940, 1912);
        assert_eq!((y, h), (0, 2880));
        assert_eq!(w, 4428); // 2880 * 2940 / 1912 = 4428.4
        assert_eq!(x, (5120 - 4428) / 2);
    }

    #[test]
    fn crop_taller_source_trims_top_and_bottom() {
        let (x, y, w, h) = crop_rect(1000, 1000, 1600, 900);
        assert_eq!((x, w), (0, 1000));
        assert_eq!(h, 563); // 1000 / (16/9) = 562.5
        assert_eq!(y, (1000 - 563) / 2);
    }

    #[test]
    fn crop_same_aspect_is_identity() {
        assert_eq!(crop_rect(5120, 2880, 2560, 1440), (0, 0, 5120, 2880));
    }

    #[test]
    fn slug_basic() {
        assert_eq!(slug("Built-in Retina Display"), "built-in-retina-display");
        assert_eq!(slug("  LG  HDR 4K (2) "), "lg-hdr-4k-2");
        assert_eq!(slug("!!!"), "");
    }

    #[test]
    fn base_name_plain() {
        let p = Path::new("/x/Big Sur Coastline.jpg");
        assert_eq!(base_name(p, &[]), "big-sur-coastline");
    }

    #[test]
    fn base_name_strips_previous_output() {
        let slugs = vec![
            "built-in-retina-display".to_string(),
            "external-monitor".to_string(),
        ];
        let p = Path::new("/x/big-sur-built-in-retina-display-bar66-notchbar.png");
        assert_eq!(base_name(p, &slugs), "big-sur");
        let p = Path::new("/x/big-sur-external-monitor-bar0-notchbar.png");
        assert_eq!(base_name(p, &slugs), "big-sur");
        let p = Path::new("/x/big-sur-built-in-retina-display-bar66-r24-notchbar.png");
        assert_eq!(base_name(p, &slugs), "big-sur");
    }

    #[test]
    fn base_name_strips_older_forms() {
        assert_eq!(
            base_name(Path::new("/x/sky-notchbar-notchbar.png"), &[]),
            "sky"
        );
        assert_eq!(base_name(Path::new("/x/sky-bar52.png"), &[]), "sky");
        // "-bar" not followed by a digit is part of the name.
        assert_eq!(base_name(Path::new("/x/sky-barn.png"), &[]), "sky-barn");
    }

    #[test]
    fn base_name_never_empty() {
        let slugs = vec!["display".to_string()];
        assert_eq!(
            base_name(Path::new("/x/-notchbar.png"), &slugs),
            "wallpaper"
        );
    }

    #[test]
    fn file_name_format() {
        assert_eq!(
            output_file_name("big-sur", "built-in-retina-display", 66, 0),
            "big-sur-built-in-retina-display-bar66-notchbar.png"
        );
    }

    #[test]
    fn parse_bar_forms() {
        assert_eq!(parse_bar("24"), Ok(BarSpec::Fallback(24.0)));
        assert_eq!(
            parse_bar("Built-In=40"),
            Ok(BarSpec::Override("built-in".into(), 40.0))
        );
        assert!(parse_bar("abc").is_err());
        assert!(parse_bar("=5").is_err());
        assert!(parse_bar("x=-1").is_err());
    }

    #[test]
    fn effective_band_rules() {
        let s = BarSettings::from_specs(&["24".into(), "external=28".into()]).unwrap();
        // measured band used when present
        assert_eq!(s.effective_band("Built-in Retina Display", 33.0), 33.0);
        // fallback when nothing measured
        assert_eq!(s.effective_band("Other", 0.0), 24.0);
        // override beats both, case-insensitive substring
        assert_eq!(s.effective_band("My EXTERNAL Panel", 0.0), 28.0);
        assert_eq!(s.effective_band("My External Panel", 33.0), 28.0);
    }

    #[test]
    fn override_can_change_built_in_and_first_match_wins() {
        let s = BarSettings::from_specs(&["built-in=40".into(), "built=10".into()]).unwrap();
        assert_eq!(s.effective_band("Built-in Retina Display", 33.0), 40.0);
    }

    #[test]
    fn last_bare_bar_wins() {
        let s = BarSettings::from_specs(&["10".into(), "20".into()]).unwrap();
        assert_eq!(s.fallback, 20.0);
    }

    #[test]
    fn superseded_uses_keep_list_only() {
        let existing: Vec<PathBuf> = [
            "/w/a-d1-bar66-notchbar.png",
            "/w/a-d1-bar50-notchbar.png",
            "/w/b-d2-bar0-notchbar.png",
            "/w/unrelated.png",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        let keep = vec![
            PathBuf::from("/w/a-d1-bar66-notchbar.png"),
            PathBuf::from("/w/b-d2-bar0-notchbar.png"),
        ];
        assert_eq!(
            superseded(&existing, &keep),
            vec![PathBuf::from("/w/a-d1-bar50-notchbar.png")]
        );
    }

    #[test]
    fn flatten_heic_only() {
        assert!(needs_flatten(Path::new("/x/a.HEIC")));
        assert!(needs_flatten(Path::new("/x/a.heif")));
        assert!(!needs_flatten(Path::new("/x/a.jpg")));
        assert!(!needs_flatten(Path::new("/x/noext")));
    }
}
