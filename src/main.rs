use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gtk4::gdk::{Display, DragAction, FileList, Key};
use gtk4::glib::{self, Propagation};
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, DropTarget,
    EventControllerKey, FileDialog, FileFilter, HeaderBar, Image, Label, MediaFile, Orientation,
    Overlay, Picture, Scale, Snapshot, Stack, ToggleButton, gio,
};

const APP_ID: &str = "org.fedora.RustPlayer";
const SEEK_STEP_US: i64 = 10_000_000;
const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm", "m4v", "flv", "wmv"];

const APP_CSS: &str = r#"
.video-stage {
    background-color: #0b0b0e;
}

.empty-state {
    color: rgba(255, 255, 255, 0.55);
}

.control-dock {
    background-color: rgba(20, 20, 26, 0.82);
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 14px;
    padding: 8px 14px;
    color: #ffffff;
}

.control-dock button,
.control-dock togglebutton {
    color: #f2f2f2;
    border-radius: 9999px;
    min-width: 34px;
    min-height: 34px;
}

.control-dock button:hover,
.control-dock togglebutton:hover {
    background-color: rgba(255, 255, 255, 0.14);
}

.play-primary {
    background-color: #3584e4;
    color: #ffffff;
    min-width: 40px;
    min-height: 40px;
}

.play-primary:hover {
    background-color: #4a95eb;
}

.time-label {
    font-size: 12px;
    font-feature-settings: "tnum";
    color: rgba(255, 255, 255, 0.85);
    margin-left: 6px;
}

.osd-badge {
    background-color: rgba(20, 20, 26, 0.88);
    color: #ffffff;
    border: 1px solid rgba(255, 255, 255, 0.15);
    border-radius: 9999px;
    padding: 6px 14px;
    font-size: 13px;
}
"#;

struct PlayerState {
    playlist: Vec<PathBuf>,
    current_index: usize,
    media_file: Option<MediaFile>,
    is_pip: bool,
    updating_seek: bool,
}

impl PlayerState {
    fn new() -> Self {
        Self {
            playlist: Vec::new(),
            current_index: 0,
            media_file: None,
            is_pip: false,
            updating_seek: false,
        }
    }
}

fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_data(APP_CSS);
    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    app.connect_startup(|_| load_css());
    app.connect_activate(|app| build_ui(app, None));
    app.connect_open(|app, files, _| {
        let first_file = files.first().cloned();
        build_ui(app, first_file);
    });

    app.run()
}

fn is_video_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| VIDEO_EXTS.contains(&ext.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn scan_folder(path: &Path) -> (Vec<PathBuf>, usize) {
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

fn format_time(us: i64) -> String {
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

fn show_osd(label: &Label, text: &str) {
    label.set_text(text);
    label.set_visible(true);
    let label_clone = label.clone();
    glib::timeout_add_local_once(Duration::from_secs(2), move || {
        label_clone.set_visible(false);
    });
}

fn load_video(
    file: &gio::File,
    picture: &Picture,
    stage_stack: &Stack,
    window: &ApplicationWindow,
    play_btn: &Button,
    loop_btn: &ToggleButton,
    vol_scale: &Scale,
    state: &Rc<RefCell<PlayerState>>,
    rescan_folder: bool,
) {
    if let Some(path) = file.path() {
        if rescan_folder {
            let (playlist, idx) = scan_folder(&path);
            let mut st = state.borrow_mut();
            st.playlist = playlist;
            st.current_index = idx;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            window.set_title(Some(&format!("{name} — Fedora Rust Player")));
        }
    }

    if let Some(old) = state.borrow_mut().media_file.take() {
        old.pause();
    }

    let media = MediaFile::for_file(file);
    media.set_loop(loop_btn.is_active());
    media.set_volume(vol_scale.value());
    media.play();

    picture.set_paintable(Some(&media));
    stage_stack.set_visible_child_name("video");
    play_btn.set_icon_name("media-playback-pause-symbolic");
    state.borrow_mut().media_file = Some(media);
}

fn take_screenshot(
    window: &ApplicationWindow,
    state: &Rc<RefCell<PlayerState>>,
    osd_label: &Label,
) {
    let media = match state.borrow().media_file.clone() {
        Some(m) => m,
        None => return,
    };

    let width = media.intrinsic_width() as f64;
    let height = media.intrinsic_height() as f64;
    if width <= 0.0 || height <= 0.0 {
        return;
    }

    let Some(renderer) = window.native().and_then(|n| n.renderer()) else {
        return;
    };

    let snapshot = Snapshot::new();
    media.snapshot(&snapshot, width, height);
    let Some(node) = snapshot.to_node() else {
        return;
    };

    let texture = renderer.render_texture(&node, None);
    let mut dir = glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(|| PathBuf::from("."));
    dir.push("Screenshots");
    let _ = fs::create_dir_all(&dir);

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let out_path = dir.join(format!("player_shot_{ts}.png"));

    if texture.save_to_png(&out_path).is_ok() {
        show_osd(osd_label, &format!("Saved screenshot: player_shot_{ts}.png"));
    } else {
        show_osd(osd_label, "Screenshot failed");
    }
}

fn build_ui(app: &Application, initial_file: Option<gio::File>) {
    let state = Rc::new(RefCell::new(PlayerState::new()));

    // Empty state placeholder
    let empty_icon = Image::builder()
        .icon_name("video-x-generic-symbolic")
        .pixel_size(72)
        .build();
    let empty_title = Label::new(Some("Drop a video here or click Open"));
    let empty_box = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .halign(Align::Center)
        .valign(Align::Center)
        .css_classes(["empty-state"])
        .build();
    empty_box.append(&empty_icon);
    empty_box.append(&empty_title);

    // Video surface
    let picture = Picture::builder()
        .can_shrink(true)
        .hexpand(true)
        .vexpand(true)
        .build();

    let stage_stack = Stack::new();
    stage_stack.add_css_class("video-stage");
    stage_stack.add_named(&empty_box, Some("empty"));
    stage_stack.add_named(&picture, Some("video"));
    stage_stack.set_visible_child_name("empty");

    // Floating OSD notification badge
    let osd_label = Label::builder()
        .halign(Align::Center)
        .valign(Align::Start)
        .margin_top(16)
        .visible(false)
        .css_classes(["osd-badge"])
        .build();

    // Floating button to exit PiP mode
    let exit_pip_btn = Button::builder()
        .icon_name("view-restore-symbolic")
        .tooltip_text("Exit PiP (Esc)")
        .halign(Align::End)
        .valign(Align::Start)
        .margin_top(10)
        .margin_end(10)
        .visible(false)
        .css_classes(["osd-badge"])
        .build();

    // Header bar with symbolic icons
    let open_btn = Button::builder()
        .icon_name("document-open-symbolic")
        .tooltip_text("Open Video")
        .build();
    let pip_btn = ToggleButton::builder()
        .icon_name("view-dual-symbolic")
        .tooltip_text("Picture-in-Picture (I)")
        .build();
    let shot_btn = Button::builder()
        .icon_name("camera-photo-symbolic")
        .tooltip_text("Take Screenshot (S)")
        .build();
    let loop_btn = ToggleButton::builder()
        .icon_name("media-playlist-repeat-symbolic")
        .tooltip_text("Loop Video")
        .build();

    let header = HeaderBar::new();
    header.pack_start(&open_btn);
    header.pack_end(&loop_btn);
    header.pack_end(&shot_btn);
    header.pack_end(&pip_btn);

    // Floating control dock
    let seek_scale = Scale::with_range(Orientation::Horizontal, 0.0, 1000.0, 1.0);
    seek_scale.set_draw_value(false);
    seek_scale.set_hexpand(true);

    let prev_btn = Button::builder()
        .icon_name("media-skip-backward-symbolic")
        .tooltip_text("Previous Video (P)")
        .css_classes(["flat"])
        .build();
    let back_btn = Button::builder()
        .icon_name("media-seek-backward-symbolic")
        .tooltip_text("Back 10s (Left)")
        .css_classes(["flat"])
        .build();
    let play_btn = Button::builder()
        .icon_name("media-playback-start-symbolic")
        .tooltip_text("Play / Pause (Space)")
        .css_classes(["play-primary"])
        .build();
    let stop_btn = Button::builder()
        .icon_name("media-playback-stop-symbolic")
        .tooltip_text("Stop")
        .css_classes(["flat"])
        .build();
    let fwd_btn = Button::builder()
        .icon_name("media-seek-forward-symbolic")
        .tooltip_text("Forward 10s (Right)")
        .css_classes(["flat"])
        .build();
    let next_btn = Button::builder()
        .icon_name("media-skip-forward-symbolic")
        .tooltip_text("Next Video (N)")
        .css_classes(["flat"])
        .build();

    let mute_btn = ToggleButton::builder()
        .icon_name("audio-volume-high-symbolic")
        .tooltip_text("Mute (M)")
        .css_classes(["flat"])
        .build();
    let full_btn = Button::builder()
        .icon_name("view-fullscreen-symbolic")
        .tooltip_text("Fullscreen (F)")
        .css_classes(["flat"])
        .build();

    let vol_scale = Scale::with_range(Orientation::Horizontal, 0.0, 1.0, 0.05);
    vol_scale.set_value(0.8);
    vol_scale.set_draw_value(false);
    vol_scale.set_size_request(95, -1);

    let time_label = Label::builder()
        .label("00:00 / 00:00")
        .css_classes(["time-label"])
        .build();

    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    let btn_row = GtkBox::new(Orientation::Horizontal, 4);
    btn_row.set_valign(Align::Center);
    btn_row.append(&prev_btn);
    btn_row.append(&back_btn);
    btn_row.append(&play_btn);
    btn_row.append(&stop_btn);
    btn_row.append(&fwd_btn);
    btn_row.append(&next_btn);
    btn_row.append(&time_label);
    btn_row.append(&spacer);
    btn_row.append(&mute_btn);
    btn_row.append(&vol_scale);
    btn_row.append(&full_btn);

    let controls_box = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(4)
        .halign(Align::Fill)
        .valign(Align::End)
        .margin_start(18)
        .margin_end(18)
        .margin_bottom(14)
        .css_classes(["control-dock"])
        .build();
    controls_box.append(&seek_scale);
    controls_box.append(&btn_row);

    let overlay = Overlay::new();
    overlay.set_child(Some(&stage_stack));
    overlay.add_overlay(&controls_box);
    overlay.add_overlay(&osd_label);
    overlay.add_overlay(&exit_pip_btn);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Fedora Rust Player")
        .default_width(980)
        .default_height(580)
        .titlebar(&header)
        .child(&overlay)
        .build();

    // Toggle PiP mode
    let toggle_pip = {
        let window = window.clone();
        let header = header.clone();
        let controls_box = controls_box.clone();
        let exit_pip_btn = exit_pip_btn.clone();
        let pip_btn = pip_btn.clone();
        let state = state.clone();
        move |enable: bool| {
            state.borrow_mut().is_pip = enable;
            header.set_visible(!enable);
            controls_box.set_visible(!enable);
            exit_pip_btn.set_visible(enable);
            if pip_btn.is_active() != enable {
                pip_btn.set_active(enable);
            }
            if enable {
                window.unfullscreen();
                window.set_default_size(420, 236);
            } else {
                window.set_default_size(980, 580);
            }
        }
    };

    // Step Next (+1) or Prev (-1)
    let step_playlist = {
        let picture = picture.clone();
        let stack = stage_stack.clone();
        let window = window.clone();
        let play_btn = play_btn.clone();
        let loop_btn = loop_btn.clone();
        let vol_scale = vol_scale.clone();
        let state = state.clone();
        move |delta: isize| {
            let next_path = {
                let mut st = state.borrow_mut();
                if st.playlist.is_empty() {
                    return;
                }
                let len = st.playlist.len() as isize;
                st.current_index = ((st.current_index as isize + delta).rem_euclid(len)) as usize;
                st.playlist[st.current_index].clone()
            };
            let file = gio::File::for_path(next_path);
            load_video(
                &file, &picture, &stack, &window, &play_btn, &loop_btn, &vol_scale, &state, false,
            );
        }
    };

    // Open file dialog
    {
        let (win, pic, stack, play_b, loop_b, vol_s, st) = (
            window.clone(),
            picture.clone(),
            stage_stack.clone(),
            play_btn.clone(),
            loop_btn.clone(),
            vol_scale.clone(),
            state.clone(),
        );
        open_btn.connect_clicked(move |_| {
            let filter = FileFilter::new();
            filter.set_name(Some("Video Files"));
            filter.add_mime_type("video/*");
            let filters = gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let dialog = FileDialog::builder()
                .title("Select a Video")
                .filters(&filters)
                .build();

            let (win_i, pic_i, stack_i, play_i, loop_i, vol_i, st_i) = (
                win.clone(),
                pic.clone(),
                stack.clone(),
                play_b.clone(),
                loop_b.clone(),
                vol_s.clone(),
                st.clone(),
            );
            dialog.open(Some(&win), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    load_video(
                        &file, &pic_i, &stack_i, &win_i, &play_i, &loop_i, &vol_i, &st_i, true,
                    );
                }
            });
        });
    }

    // Play / Pause
    {
        let st = state.clone();
        let play_b = play_btn.clone();
        play_btn.connect_clicked(move |_| {
            if let Some(media) = st.borrow().media_file.as_ref() {
                if media.is_playing() {
                    media.pause();
                    play_b.set_icon_name("media-playback-start-symbolic");
                } else {
                    media.play();
                    play_b.set_icon_name("media-playback-pause-symbolic");
                }
            }
        });
    }

    // Stop
    {
        let st = state.clone();
        let play_b = play_btn.clone();
        stop_btn.connect_clicked(move |_| {
            if let Some(media) = st.borrow().media_file.as_ref() {
                media.pause();
                media.seek(0);
                play_b.set_icon_name("media-playback-start-symbolic");
            }
        });
    }

    // Seek -10s / +10s
    {
        let st = state.clone();
        back_btn.connect_clicked(move |_| {
            if let Some(media) = st.borrow().media_file.as_ref() {
                media.seek((media.timestamp() - SEEK_STEP_US).max(0));
            }
        });
    }
    {
        let st = state.clone();
        fwd_btn.connect_clicked(move |_| {
            if let Some(media) = st.borrow().media_file.as_ref() {
                media.seek((media.timestamp() + SEEK_STEP_US).min(media.duration()));
            }
        });
    }

    // Next / Prev
    {
        let step = step_playlist.clone();
        next_btn.connect_clicked(move |_| step(1));
    }
    {
        let step = step_playlist.clone();
        prev_btn.connect_clicked(move |_| step(-1));
    }

    // Fullscreen button
    {
        let win = window.clone();
        let toggle = toggle_pip.clone();
        full_btn.connect_clicked(move |_| {
            if win.is_fullscreen() {
                win.unfullscreen();
            } else {
                toggle(false);
                win.fullscreen();
            }
        });
    }

    // Loop, Mute, Volume
    {
        let st = state.clone();
        loop_btn.connect_toggled(move |btn| {
            if let Some(media) = st.borrow().media_file.as_ref() {
                media.set_loop(btn.is_active());
            }
        });
    }
    {
        let st = state.clone();
        mute_btn.connect_toggled(move |btn| {
            let muted = btn.is_active();
            btn.set_icon_name(if muted {
                "audio-volume-muted-symbolic"
            } else {
                "audio-volume-high-symbolic"
            });
            if let Some(media) = st.borrow().media_file.as_ref() {
                media.set_muted(muted);
            }
        });
    }
    {
        let st = state.clone();
        vol_scale.connect_value_changed(move |scale| {
            if let Some(media) = st.borrow().media_file.as_ref() {
                media.set_volume(scale.value());
            }
        });
    }

    // Seek bar scrub
    {
        let st = state.clone();
        seek_scale.connect_value_changed(move |scale| {
            if st.borrow().updating_seek {
                return;
            }
            if let Some(media) = st.borrow().media_file.as_ref() {
                let dur = media.duration();
                if dur > 0 {
                    let target = ((scale.value() / 1000.0) * dur as f64) as i64;
                    media.seek(target);
                }
            }
        });
    }

    // Screenshot & PiP
    {
        let (win, st, osd) = (window.clone(), state.clone(), osd_label.clone());
        shot_btn.connect_clicked(move |_| take_screenshot(&win, &st, &osd));
    }
    {
        let toggle = toggle_pip.clone();
        pip_btn.connect_toggled(move |btn| toggle(btn.is_active()));
    }
    {
        let toggle = toggle_pip.clone();
        exit_pip_btn.connect_clicked(move |_| toggle(false));
    }

    // Drag-and-drop
    {
        let drop_target = DropTarget::new(FileList::static_type(), DragAction::COPY);
        let (pic, stack, win, play_b, loop_b, vol_s, st) = (
            picture.clone(),
            stage_stack.clone(),
            window.clone(),
            play_btn.clone(),
            loop_btn.clone(),
            vol_scale.clone(),
            state.clone(),
        );
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(file_list) = value.get::<FileList>() {
                if let Some(file) = file_list.files().first() {
                    load_video(file, &pic, &stack, &win, &play_b, &loop_b, &vol_s, &st, true);
                    return true;
                }
            }
            false
        });
        window.add_controller(drop_target);
    }

    // Keyboard shortcuts
    {
        let key_ctrl = EventControllerKey::new();
        let (st, win, play_b, vol_s, mute_b, osd) = (
            state.clone(),
            window.clone(),
            play_btn.clone(),
            vol_scale.clone(),
            mute_btn.clone(),
            osd_label.clone(),
        );
        let step = step_playlist.clone();
        let toggle = toggle_pip.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, _| match key {
            Key::space => {
                play_b.emit_clicked();
                Propagation::Stop
            }
            Key::n | Key::N => {
                step(1);
                Propagation::Stop
            }
            Key::p | Key::P => {
                step(-1);
                Propagation::Stop
            }
            Key::s | Key::S => {
                take_screenshot(&win, &st, &osd);
                Propagation::Stop
            }
            Key::i | Key::I => {
                let next_pip = !st.borrow().is_pip;
                toggle(next_pip);
                Propagation::Stop
            }
            Key::f | Key::F | Key::F11 => {
                if win.is_fullscreen() {
                    win.unfullscreen();
                } else {
                    toggle(false);
                    win.fullscreen();
                }
                Propagation::Stop
            }
            Key::Escape => {
                if st.borrow().is_pip {
                    toggle(false);
                    Propagation::Stop
                } else if win.is_fullscreen() {
                    win.unfullscreen();
                    Propagation::Stop
                } else {
                    Propagation::Proceed
                }
            }
            Key::Right => {
                if let Some(m) = st.borrow().media_file.as_ref() {
                    m.seek((m.timestamp() + SEEK_STEP_US).min(m.duration()));
                }
                Propagation::Stop
            }
            Key::Left => {
                if let Some(m) = st.borrow().media_file.as_ref() {
                    m.seek((m.timestamp() - SEEK_STEP_US).max(0));
                }
                Propagation::Stop
            }
            Key::Up => {
                vol_s.set_value((vol_s.value() + 0.1).min(1.0));
                Propagation::Stop
            }
            Key::Down => {
                vol_s.set_value((vol_s.value() - 0.1).max(0.0));
                Propagation::Stop
            }
            Key::m | Key::M => {
                mute_b.set_active(!mute_b.is_active());
                Propagation::Stop
            }
            _ => Propagation::Proceed,
        });
        window.add_controller(key_ctrl);
    }

    // Periodic UI sync
    {
        let st = state.clone();
        let seek_s = seek_scale.clone();
        let time_l = time_label.clone();
        glib::timeout_add_local(Duration::from_millis(250), move || {
            let media_opt = st.borrow().media_file.clone();
            if let Some(media) = media_opt {
                let cur = media.timestamp();
                let dur = media.duration();
                if dur > 0 {
                    st.borrow_mut().updating_seek = true;
                    seek_s.set_value((cur as f64 / dur as f64) * 1000.0);
                    st.borrow_mut().updating_seek = false;
                    time_l.set_text(&format!("{} / {}", format_time(cur), format_time(dur)));
                }
            }
            glib::ControlFlow::Continue
        });
    }

    if let Some(file) = initial_file {
        load_video(
            &file,
            &picture,
            &stage_stack,
            &window,
            &play_btn,
            &loop_btn,
            &vol_scale,
            &state,
            true,
        );
    }

    window.present();
}
