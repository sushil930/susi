use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm", "m4v", "flv", "wmv"];
pub const SUBTITLE_EXTS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub"];
pub const PLAYBACK_SPEEDS: &[f64] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

const MIN_RESUME_SECS: f64 = 5.0;
const END_MARGIN_SECS: f64 = 10.0;
const END_MARGIN_RATIO: f64 = 0.95;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickZone {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackInfo {
    pub id: i64,
    pub kind: TrackKind,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub selected: bool,
    pub external: bool,
}

/// Returns `true` if `path` has a supported video file extension (case-insensitive).
pub fn is_video_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| VIDEO_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Scans `path`'s parent directory for video files, returning a sorted playlist
/// and the index of `path` within it.
pub fn scan_folder(path: &Path) -> (Vec<PathBuf>, usize) {
    let mut files: Vec<PathBuf> = path
        .parent()
        .and_then(|dir| fs::read_dir(dir).ok())
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_video_file(p))
                .collect()
        })
        .unwrap_or_default();

    files.sort();
    let idx = files.iter().position(|p| p == path).unwrap_or(0);
    if files.is_empty() {
        files.push(path.to_path_buf());
    }
    (files, idx)
}

/// Builds a playlist from multiple explicitly opened/dropped paths.
/// Falls back to scanning the parent folder when only a single path is provided.
pub fn build_playlist_from_paths(paths: &[PathBuf]) -> Option<(Vec<PathBuf>, usize)> {
    if paths.is_empty() {
        return None;
    }
    if paths.len() == 1 {
        return Some(scan_folder(&paths[0]));
    }

    let video_paths: Vec<PathBuf> = paths
        .iter()
        .filter(|p| p.is_file() && is_video_file(p))
        .cloned()
        .collect();

    if video_paths.is_empty() {
        Some((vec![paths[0].clone()], 0))
    } else {
        Some((video_paths, 0))
    }
}

/// Computes the wrapped playlist index after stepping by `delta`.
pub fn step_index(current: usize, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let next = (current as isize + delta).rem_euclid(len as isize);
    Some(next as usize)
}

/// Formats a duration in microseconds as `MM:SS` or `HH:MM:SS`.
pub fn format_time(us: i64) -> String {
    let total_secs = (us.max(0) / 1_000_000) as u64;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

/// Generates a collision-free screenshot file path inside `dir`.
pub fn unique_screenshot_path(dir: &Path) -> PathBuf {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    let candidate = dir.join(format!("player_shot_{millis}.png"));
    if !candidate.exists() {
        return candidate;
    }

    let mut suffix = 1u32;
    loop {
        let numbered = dir.join(format!("player_shot_{millis}_{suffix}.png"));
        if !numbered.exists() {
            return numbered;
        }
        suffix += 1;
    }
}

/// Returns `true` if `path` has a supported subtitle file extension (case-insensitive).
pub fn is_subtitle_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUBTITLE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Finds subtitle files in the same directory matching the video's filename stem
/// (`<stem>.<ext>` or `<stem>.<tag>.<ext>`).
pub fn find_matching_subtitles(video_path: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (
        video_path.parent(),
        video_path.file_stem().and_then(|s| s.to_str()),
    ) else {
        return Vec::new();
    };
    let stem_lower = stem.to_ascii_lowercase();
    let prefix = format!("{stem_lower}.");

    let mut matches: Vec<PathBuf> = fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            if !p.is_file() || !is_subtitle_file(p) {
                return false;
            }
            let Some(sub_stem) = p.file_stem().and_then(|s| s.to_str()) else {
                return false;
            };
            let sub_lower = sub_stem.to_ascii_lowercase();
            sub_lower == stem_lower || sub_lower.starts_with(&prefix)
        })
        .collect();

    matches.sort();
    matches
}

/// Steps playback speed up or down along `PLAYBACK_SPEEDS`, clamping at both ends.
pub fn step_speed(current: f64, delta: isize) -> f64 {
    let base = if current.is_finite() { current } else { 1.0 };
    let nearest_idx = PLAYBACK_SPEEDS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            (*a - base)
                .abs()
                .partial_cmp(&(*b - base).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(idx, _)| idx)
        .unwrap_or(3);

    let next_idx = (nearest_idx as isize + delta)
        .clamp(0, (PLAYBACK_SPEEDS.len() - 1) as isize) as usize;
    PLAYBACK_SPEEDS[next_idx]
}

/// Formats a playback speed like `1x`, `1.25x`, or `1.5x`.
pub fn format_speed(speed: f64) -> String {
    let s = format!("{speed:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}x")
}

/// Splits a surface width into left, center, and right thirds for double-click seeking.
pub fn classify_click_zone(x: f64, width: f64) -> ClickZone {
    if width <= 0.0 {
        return ClickZone::Center;
    }
    let ratio = x / width;
    if ratio < (1.0 / 3.0) {
        ClickZone::Left
    } else if ratio > (2.0 / 3.0) {
        ClickZone::Right
    } else {
        ClickZone::Center
    }
}

/// Returns `true` when the pointer actually moved beyond jitter (> 1.5 px).
pub fn should_reveal_on_motion(prev: Option<(f64, f64)>, next: (f64, f64)) -> bool {
    let Some((px, py)) = prev else {
        return false;
    };
    (next.0 - px).hypot(next.1 - py) > 1.5
}

/// Returns `true` when `position_secs` is worth remembering and resuming later.
pub fn should_resume_position(position_secs: f64, duration_secs: f64) -> bool {
    if !position_secs.is_finite() || position_secs < MIN_RESUME_SECS {
        return false;
    }
    if duration_secs > 0.0 && duration_secs.is_finite() {
        if duration_secs - position_secs <= END_MARGIN_SECS {
            return false;
        }
        if position_secs / duration_secs >= END_MARGIN_RATIO {
            return false;
        }
    }
    true
}

/// Formats an audio or subtitle track for menus and OSD badges.
pub fn format_track_label(track: &TrackInfo) -> String {
    let mut label = match track.title.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(title) => title.trim().to_string(),
        None => format!("Track {}", track.id),
    };
    if let Some(lang) = track.lang.as_deref().filter(|l| !l.trim().is_empty()) {
        label.push_str(&format!(" ({})", lang.trim()));
    }
    if track.external {
        label.push_str(" [External]");
    }
    label
}

/// Cycles to the next track ID. When `allow_off` is true, cycles through `None` (Off) as well.
pub fn cycle_track_id(ids: &[i64], current: Option<i64>, allow_off: bool) -> Option<i64> {
    if ids.is_empty() {
        return None;
    }
    match current {
        None => Some(ids[0]),
        Some(cur) => {
            if let Some(pos) = ids.iter().position(|&id| id == cur) {
                if pos + 1 < ids.len() {
                    Some(ids[pos + 1])
                } else if allow_off {
                    None
                } else {
                    Some(ids[0])
                }
            } else {
                Some(ids[0])
            }
        }
    }
}

fn escape_tsv(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_tsv(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Debug, Default)]
pub struct PositionStore {
    entries: BTreeMap<String, f64>,
}

impl PositionStore {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(path: &Path) -> Self {
        let mut entries = BTreeMap::new();
        if let Ok(content) = fs::read_to_string(path) {
            for line in content.lines() {
                if let Some((raw_path, raw_pos)) = line.split_once('\t') {
                    if let Ok(pos) = raw_pos.parse::<f64>() {
                        if pos.is_finite() && pos >= MIN_RESUME_SECS {
                            entries.insert(unescape_tsv(raw_path), pos);
                        }
                    }
                }
            }
        }
        Self { entries }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let mut content = String::new();
        for (file_path, pos) in &self.entries {
            content.push_str(&format!("{}\t{pos:.3}\n", escape_tsv(file_path)));
        }
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("positions"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, content)?;
        fs::rename(&tmp_path, path)
    }

    pub fn get(&self, file_path: &Path) -> Option<f64> {
        let key = file_path.to_string_lossy();
        self.entries.get(key.as_ref()).copied()
    }

    pub fn record(&mut self, file_path: &Path, position_secs: f64, duration_secs: f64) {
        let key = file_path.to_string_lossy().into_owned();
        if should_resume_position(position_secs, duration_secs) {
            self.entries.insert(key, position_secs);
        } else {
            self.entries.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("fedora_player_test_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn video_extension_check_is_case_insensitive() {
        assert!(is_video_file(Path::new("movie.mp4")));
        assert!(is_video_file(Path::new("CLIP.MKV")));
        assert!(is_video_file(Path::new("/tmp/a.WebM")));
        assert!(!is_video_file(Path::new("notes.txt")));
        assert!(!is_video_file(Path::new("no_extension")));
    }

    #[test]
    fn format_time_handles_negative_minutes_and_hours() {
        assert_eq!(format_time(-5_000_000), "00:00");
        assert_eq!(format_time(0), "00:00");
        assert_eq!(format_time(65_000_000), "01:05");
        assert_eq!(format_time(3_661_000_000), "01:01:01");
    }

    #[test]
    fn step_index_wraps_forward_and_backward() {
        assert_eq!(step_index(0, 0, 1), None);
        assert_eq!(step_index(0, 3, 1), Some(1));
        assert_eq!(step_index(2, 3, 1), Some(0));
        assert_eq!(step_index(0, 3, -1), Some(2));
    }

    #[test]
    fn scan_folder_sorts_videos_and_finds_selected_index() {
        let dir = make_temp_dir("scan");
        let a = dir.join("01_alpha.mp4");
        let b = dir.join("02_beta.mkv");
        let txt = dir.join("readme.txt");
        fs::write(&b, b"").unwrap();
        fs::write(&a, b"").unwrap();
        fs::write(&txt, b"").unwrap();

        let (playlist, idx) = scan_folder(&b);
        assert_eq!(playlist, vec![a, b]);
        assert_eq!(idx, 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_playlist_filters_multi_file_selection() {
        let dir = make_temp_dir("multi");
        let v1 = dir.join("v1.mp4");
        let v2 = dir.join("v2.mov");
        let doc = dir.join("notes.md");
        fs::write(&v1, b"").unwrap();
        fs::write(&v2, b"").unwrap();
        fs::write(&doc, b"").unwrap();

        let (playlist, idx) = build_playlist_from_paths(&[v1.clone(), doc, v2.clone()]).unwrap();
        assert_eq!(playlist, vec![v1, v2]);
        assert_eq!(idx, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_screenshot_path_avoids_overwriting_existing() {
        let dir = make_temp_dir("shot");
        let first = unique_screenshot_path(&dir);
        fs::write(&first, b"png").unwrap();
        let second = unique_screenshot_path(&dir);
        assert_ne!(first, second);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn subtitle_extension_check_is_case_insensitive() {
        assert!(is_subtitle_file(Path::new("movie.srt")));
        assert!(is_subtitle_file(Path::new("anime.ASS")));
        assert!(is_subtitle_file(Path::new("clip.Vtt")));
        assert!(is_subtitle_file(Path::new("old.ssa")));
        assert!(!is_subtitle_file(Path::new("movie.mp4")));
        assert!(!is_subtitle_file(Path::new("README")));
    }

    #[test]
    fn find_matching_subtitles_matches_exact_and_lang_suffix_only() {
        let dir = make_temp_dir("subs");
        let video = dir.join("film.mkv");
        let exact = dir.join("film.srt");
        let lang = dir.join("film.en.ass");
        let sequel = dir.join("film_2.srt");
        let other = dir.join("other.vtt");
        for f in [&video, &exact, &lang, &sequel, &other] {
            fs::write(f, b"").unwrap();
        }

        let found = find_matching_subtitles(&video);
        assert_eq!(found, vec![lang, exact]);

        let upper_video = dir.join("Clip.MP4");
        let upper_sub = dir.join("CLIP.SRT");
        let non_match = dir.join("clip2.srt");
        for f in [&upper_video, &upper_sub, &non_match] {
            fs::write(f, b"").unwrap();
        }
        assert_eq!(find_matching_subtitles(&upper_video), vec![upper_sub]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn step_speed_clamps_and_formats_cleanly() {
        assert_eq!(step_speed(1.0, 1), 1.25);
        assert_eq!(step_speed(1.0, -1), 0.75);
        assert_eq!(step_speed(2.0, 1), 2.0);
        assert_eq!(step_speed(0.25, -1), 0.25);
        assert_eq!(step_speed(f64::NAN, 1), 1.25);
        assert_eq!(format_speed(1.0), "1x");
        assert_eq!(format_speed(1.5), "1.5x");
        assert_eq!(format_speed(1.25), "1.25x");
    }

    #[test]
    fn classify_click_zone_splits_left_center_right() {
        assert_eq!(classify_click_zone(100.0, 900.0), ClickZone::Left);
        assert_eq!(classify_click_zone(450.0, 900.0), ClickZone::Center);
        assert_eq!(classify_click_zone(800.0, 900.0), ClickZone::Right);
        assert_eq!(classify_click_zone(0.0, 0.0), ClickZone::Center);
    }

    #[test]
    fn should_resume_position_skips_near_start_and_near_end() {
        assert!(!should_resume_position(3.0, 120.0));
        assert!(should_resume_position(45.0, 120.0));
        assert!(!should_resume_position(115.0, 120.0));
        assert!(!should_resume_position(97.0, 100.0));
        assert!(!should_resume_position(f64::NAN, 100.0));
        assert!(!should_resume_position(f64::INFINITY, 100.0));
        assert!(should_resume_position(30.0, 0.0));
    }

    #[test]
    fn position_store_roundtrips_and_handles_tabs_and_removal() {
        let dir = make_temp_dir("positions");
        let store_path = dir.join("positions.tsv");
        let mut store = PositionStore::new();
        let p1 = Path::new("/videos/my\tmovie\\2026\npart1.mp4");
        let p2 = Path::new("/videos/clip.mkv");

        store.record(p1, 42.5, 300.0);
        store.record(p2, 295.0, 300.0); // near end -> removed / not stored
        store.save(&store_path).unwrap();

        fs::OpenOptions::new()
            .append(true)
            .open(&store_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, b"badline\nfoo\tNaN\nbar\t1.0\n"))
            .unwrap();

        let loaded = PositionStore::load(&store_path);
        assert_eq!(loaded.get(p1), Some(42.5));
        assert_eq!(loaded.get(p2), None);
        assert_eq!(loaded.get(Path::new("foo")), None);
        assert_eq!(loaded.get(Path::new("bar")), None);

        // Saving to a bare filename inside a temp working dir should not fail on empty parent
        let bare_dir = make_temp_dir("bare_save");
        let bare_target = bare_dir.join("bare.tsv");
        let rel_store = PositionStore::load(&bare_target);
        assert!(rel_store.save(Path::new(&format!(
            "{}/sub/../bare2.tsv",
            bare_dir.display()
        ))).is_ok());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&bare_dir);
    }

    #[test]
    fn format_track_label_uses_title_lang_and_external_flag() {
        let t1 = TrackInfo {
            id: 1,
            kind: TrackKind::Subtitle,
            title: Some("English SDH".into()),
            lang: Some("eng".into()),
            selected: false,
            external: true,
        };
        assert_eq!(format_track_label(&t1), "English SDH (eng) [External]");

        let t2 = TrackInfo {
            id: 2,
            kind: TrackKind::Audio,
            title: None,
            lang: Some("jpn".into()),
            selected: true,
            external: false,
        };
        assert_eq!(format_track_label(&t2), "Track 2 (jpn)");

        let t3 = TrackInfo {
            id: 3,
            kind: TrackKind::Audio,
            title: None,
            lang: None,
            selected: false,
            external: false,
        };
        assert_eq!(format_track_label(&t3), "Track 3");
    }

    #[test]
    fn cycle_track_id_wraps_with_and_without_off() {
        assert_eq!(cycle_track_id(&[1, 2], None, true), Some(1));
        assert_eq!(cycle_track_id(&[1, 2], Some(1), true), Some(2));
        assert_eq!(cycle_track_id(&[1, 2], Some(2), true), None);
        assert_eq!(cycle_track_id(&[], None, true), None);

        assert_eq!(cycle_track_id(&[1, 2], Some(1), false), Some(2));
        assert_eq!(cycle_track_id(&[1, 2], Some(2), false), Some(1));
        assert_eq!(cycle_track_id(&[1, 2], None, false), Some(1));
        assert_eq!(cycle_track_id(&[], None, false), None);
    }

    #[test]
    fn should_reveal_on_motion_requires_real_pointer_movement() {
        assert!(!should_reveal_on_motion(None, (100.0, 100.0)));
        assert!(!should_reveal_on_motion(Some((100.0, 100.0)), (100.0, 100.0)));
        assert!(!should_reveal_on_motion(Some((100.0, 100.0)), (100.5, 100.4)));
        assert!(should_reveal_on_motion(Some((100.0, 100.0)), (104.0, 100.0)));
        assert!(should_reveal_on_motion(Some((100.0, 100.0)), (100.0, 103.0)));
    }
}
