//! notchbar: paint a black band, exactly as tall as each display's menu bar,
//! across the top of the wallpaper so a notch disappears into it.

#[cfg(not(target_os = "macos"))]
compile_error!(
    "notchbar only supports macOS: it reads displays and sets wallpapers through AppKit."
);

mod logic;
#[cfg(target_os = "macos")]
mod mac;
mod render;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Parser;
use objc2::MainThreadMarker;

use logic::{band_points, base_name, output_file_name, slug, superseded, to_px, BarSettings};

/// Paint a black band across the top of the wallpaper on every display,
/// sized to that display's menu bar, so the notch disappears into it.
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Cli {
    /// Source image. Default: the current wallpaper of the main display.
    image: Option<PathBuf>,

    /// Write the images but do not change the wallpaper.
    #[arg(long)]
    no_set: bool,

    /// List each display with its pixel size and measured menu bar band, then exit.
    #[arg(long)]
    list: bool,

    /// Band height in points. `N` is the fallback for displays that report no
    /// menu bar. `PATTERN=N` overrides displays whose name contains PATTERN
    /// (case-insensitive), even if they report a menu bar. Repeatable.
    #[arg(long = "bar", value_name = "N | PATTERN=N")]
    bar: Vec<String>,

    /// Round the band's bottom corners into the screen edges with this radius
    /// in points, so the rounded top corners of a full-width window fit it.
    /// 0 (the default) keeps a flat band.
    #[arg(long, value_name = "PT", default_value_t = 0.0)]
    corner_radius: f64,

    /// Output folder. Default: ~/Pictures/Wallpapers
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("notchbar: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let mtm = MainThreadMarker::new().context("notchbar must run on the main thread")?;
    let bars = BarSettings::from_specs(&cli.bar).map_err(anyhow::Error::msg)?;
    if !(cli.corner_radius >= 0.0 && cli.corner_radius.is_finite()) {
        anyhow::bail!("--corner-radius must be 0 or more");
    }
    let displays = mac::displays(mtm);
    if displays.is_empty() {
        bail!("no displays found");
    }

    if cli.list {
        for d in &displays {
            let band = band_points(d.frame, d.visible);
            let note = if band > 0.0 {
                ""
            } else {
                "  (no menu bar reported; use --bar to paint one)"
            };
            println!("{}", d.name);
            println!(
                "    {}x{} px, scale {}, measured band {} pt ({} px){}",
                to_px(d.frame.w, d.scale),
                to_px(d.frame.h, d.scale),
                d.scale,
                band,
                to_px(band, d.scale),
                note
            );
        }
        return Ok(());
    }

    let source = match cli.image {
        Some(p) => p,
        None => {
            let p = mac::current_wallpaper(mtm)?;
            println!("source: current wallpaper of the main display");
            p
        }
    };
    if !source.is_file() {
        bail!("no such file: {}", source.display());
    }

    let out_dir = match cli.out {
        Some(d) => d,
        None => {
            let home = std::env::var_os("HOME").context("HOME is not set")?;
            PathBuf::from(home).join("Pictures").join("Wallpapers")
        }
    };
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let out_dir = out_dir.canonicalize()?;

    let slugs: Vec<String> = displays.iter().map(|d| slug(&d.name)).collect();
    let base = base_name(&source, &slugs);
    let src = load_image(&source)?;

    // Build every image first. Paths written by THIS run form the keep-list
    // used for clean-up later; the system is never re-queried for it.
    let mut written: Vec<(usize, PathBuf)> = Vec::new();
    for (i, d) in displays.iter().enumerate() {
        let measured = band_points(d.frame, d.visible);
        let band = bars.effective_band(&d.name, measured);
        let (w, h) = (to_px(d.frame.w, d.scale), to_px(d.frame.h, d.scale));
        let bar_px = to_px(band, d.scale);
        let display_slug = if slugs[i].is_empty() {
            format!("display{i}")
        } else {
            slugs[i].clone()
        };
        let radius_px = if bar_px > 0 {
            to_px(cli.corner_radius, d.scale)
        } else {
            0
        };
        let path = out_dir.join(output_file_name(&base, &display_slug, bar_px, radius_px));
        let img = render::render(&src, w, h, bar_px, radius_px);
        img.save(&path)
            .with_context(|| format!("cannot write {}", path.display()))?;
        if bar_px == 0 {
            println!(
                "  {:<28} {:>5}x{:<5} no band (display reports no menu bar)",
                d.name, w, h
            );
        } else {
            println!(
                "  {:<28} {:>5}x{:<5} band {} px ({} pt)",
                d.name, w, h, bar_px, band
            );
        }
        written.push((i, path));
    }

    if cli.no_set {
        println!("written to {} (wallpaper unchanged)", out_dir.display());
        return Ok(());
    }

    let mut failed = 0;
    for (i, path) in &written {
        let d = &displays[*i];
        match mac::set_wallpaper(mtm, d, path) {
            Ok(()) => println!("  set {} <- {}", d.name, file_name(path)),
            Err(e) => {
                eprintln!("notchbar: {e:#}");
                failed += 1;
            }
        }
    }

    // Clean up before touching WallpaperAgent. Skip it if any set failed, so a
    // display left on an older file keeps that file.
    if failed == 0 {
        let keep: Vec<PathBuf> = written.iter().map(|(_, p)| p.clone()).collect();
        let existing: Vec<PathBuf> = fs::read_dir(&out_dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        for old in superseded(&existing, &keep) {
            if fs::remove_file(&old).is_ok() {
                println!("  removed superseded {}", file_name(&old));
            }
        }
    }

    // Last: macOS caches wallpaper renders by path. Restarting the agent drops
    // that cache (the band height in the file name also forces a new path).
    if mac::restart_wallpaper_agent() {
        println!("restarted WallpaperAgent");
    }

    if failed > 0 {
        bail!("{failed} display(s) did not take the new wallpaper");
    }
    Ok(())
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Decode the source as RGB. HEIC/HEIF goes through `sips` first, and so does
/// any file the image crate cannot read.
fn load_image(source: &Path) -> Result<image::RgbImage> {
    if !logic::needs_flatten(source) {
        if let Ok(img) = image::open(source) {
            return Ok(img.into_rgb8());
        }
    }
    let tmp = std::env::temp_dir().join(format!("notchbar-{}.png", std::process::id()));
    mac::flatten_with_sips(source, &tmp)?;
    let img = image::open(&tmp);
    let _ = fs::remove_file(&tmp);
    Ok(img
        .with_context(|| format!("cannot decode {}", source.display()))?
        .into_rgb8())
}
