use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm", "m4v", "flv", "wmv"];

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
}
