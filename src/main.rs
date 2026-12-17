mod utils;

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gdk::{Display, DragAction, FileList, Key};
use gtk4::glib::{self, Propagation};
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, DropTarget,
    EventControllerKey, FileDialog, FileFilter, HeaderBar, Image, Label, MediaFile, Orientation,
    Overlay, Picture, PropagationPhase, Scale, Snapshot, Stack, ToggleButton, Align, gio,
};

use utils::{
    build_playlist_from_paths, format_time, step_index, unique_screenshot_path,
};

const APP_ID: &str = "org.fedora.RustPlayer";
const SEEK_STEP_US: i64 = 10_000_000;
const DEFAULT_WIDTH: i32 = 980;
const DEFAULT_HEIGHT: i32 = 580;
const PIP_WIDTH: i32 = 420;
const PIP_HEIGHT: i32 = 236;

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

type OpenFilesCallback = Rc<dyn Fn(&[gio::File])>;

struct PlayerState {
    playlist: Vec<PathBuf>,
    current_index: usize,
    media_file: Option<MediaFile>,
    is_pip: bool,
    pip_restore_size: Option<(i32, i32)>,
    updating_seek: bool,
    osd_timeout: Option<glib::SourceId>,
    sync_timeout: Option<glib::SourceId>,
}

impl PlayerState {
    fn new() -> Self {
        Self {
            playlist: Vec::new(),
            current_index: 0,
            media_file: None,
            is_pip: false,
            pip_restore_size: None,
            updating_seek: false,
            osd_timeout: None,
            sync_timeout: None,
        }
    }
}

#[derive(Clone)]
struct PlayerUi {
    window: ApplicationWindow,
    header: HeaderBar,
    controls_box: GtkBox,
    picture: Picture,
    stage_stack: Stack,
    play_btn: Button,
    loop_btn: ToggleButton,
    mute_btn: ToggleButton,
    pip_btn: ToggleButton,
    exit_pip_btn: Button,
    vol_scale: Scale,
    seek_scale: Scale,
    time_label: Label,
    osd_label: Label,
}

fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_string(APP_CSS);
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

    let open_handler: Rc<RefCell<Option<OpenFilesCallback>>> = Rc::new(RefCell::new(None));

    app.connect_startup(|_| load_css());

    {
        let handler_ref = open_handler.clone();
        app.connect_activate(move |app| {
            if let Some(win) = app.active_window() {
                win.present();
            } else {
                build_ui(app, &[], &handler_ref);
            }
        });
    }

    {
        let handler_ref = open_handler.clone();
        app.connect_open(move |app, files, _| {
            let existing_cb = handler_ref.borrow().clone();
            if app.active_window().is_some() {
                if let Some(cb) = existing_cb {
                    cb(files);
                    return;
                }
            }
            build_ui(app, files, &handler_ref);
        });
    }

    app.run()
}

fn is_current_media(state: &Rc<RefCell<PlayerState>>, media: &MediaFile) -> bool {
    state
        .borrow()
        .media_file
        .as_ref()
        .is_some_and(|active| active == media)
}

fn set_seek_value(seek_scale: &Scale, state: &Rc<RefCell<PlayerState>>, value: f64) {
    state.borrow_mut().updating_seek = true;
    seek_scale.set_value(value);
    state.borrow_mut().updating_seek = false;
}

fn update_play_icon(play_btn: &Button, is_playing: bool) {
    play_btn.set_icon_name(if is_playing {
        "media-playback-pause-symbolic"
    } else {
        "media-playback-start-symbolic"
    });
}

fn toggle_play_pause(play_btn: &Button, state: &Rc<RefCell<PlayerState>>) {
    let media = state.borrow().media_file.clone();
    if let Some(media) = media {
        if media.is_playing() {
            media.pause();
            update_play_icon(play_btn, false);
        } else {
            media.play();
            update_play_icon(play_btn, true);
        }
    }
}

fn seek_relative(state: &Rc<RefCell<PlayerState>>, delta_us: i64) {
    if let Some(media) = state.borrow().media_file.clone() {
        let raw_target = (media.timestamp() + delta_us).max(0);
        let dur = media.duration();
        let target = if dur > 0 { raw_target.min(dur) } else { raw_target };
        media.seek(target);
    }
}

fn toggle_fullscreen(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    if ui.window.is_fullscreen() {
        ui.window.unfullscreen();
    } else {
        toggle_pip(ui, state, false);
        ui.window.fullscreen();
    }
}

fn show_osd(label: &Label, state: &Rc<RefCell<PlayerState>>, text: &str) {
    if let Some(source_id) = state.borrow_mut().osd_timeout.take() {
        source_id.remove();
    }

    label.set_text(text);
    label.set_visible(true);

    let label_weak = label.downgrade();
    let state_weak = Rc::downgrade(state);
    let source_id = glib::timeout_add_local_once(Duration::from_secs(2), move || {
        if let Some(st) = state_weak.upgrade() {
            st.borrow_mut().osd_timeout = None;
        }
        if let Some(lbl) = label_weak.upgrade() {
            lbl.set_visible(false);
        }
    });
    state.borrow_mut().osd_timeout = Some(source_id);
}

fn load_video(file: &gio::File, ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    if let Some(name) = file
        .path()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| file.basename().map(|b| b.to_string_lossy().into_owned()))
    {
        ui.window
            .set_title(Some(&format!("{name} — Fedora Rust Player")));
    }

    if let Some(old) = state.borrow_mut().media_file.take() {
        old.pause();
        old.clear();
    }

    set_seek_value(&ui.seek_scale, state, 0.0);
    ui.time_label.set_text("00:00 / 00:00");

    let media = MediaFile::for_file(file);
    media.set_loop(ui.loop_btn.is_active());
    media.set_volume(ui.vol_scale.value());
    media.set_muted(ui.mute_btn.is_active());

    state.borrow_mut().media_file = Some(media.clone());

    // Keep play/pause button synchronized with actual playback state
    {
        let st = state.clone();
        let play_btn = ui.play_btn.clone();
        media.connect_playing_notify(move |m| {
            if is_current_media(&st, m) {
                update_play_icon(&play_btn, m.is_playing());
            }
        });
    }

    // Update duration immediately when metadata becomes available
    {
        let st = state.clone();
        let time_label = ui.time_label.clone();
        media.connect_duration_notify(move |m| {
            if is_current_media(&st, m) {
                let dur = m.duration();
                if dur > 0 {
                    time_label.set_text(&format!(
                        "{} / {}",
                        format_time(m.timestamp()),
                        format_time(dur)
                    ));
                }
            }
        });
    }

    // Auto-advance playlist or reset play icon on end-of-stream
    {
        let st = state.clone();
        let ui_clone = ui.clone();
        media.connect_ended_notify(move |m| {
            if !is_current_media(&st, m) || !m.is_ended() || m.is_loop() {
                return;
            }
            let next_path = {
                let mut guard = st.borrow_mut();
                if guard.current_index + 1 < guard.playlist.len() {
                    guard.current_index += 1;
                    Some(guard.playlist[guard.current_index].clone())
                } else {
                    None
                }
            };
            if let Some(path) = next_path {
                let ui_idle = ui_clone.clone();
                let st_idle = st.clone();
                glib::idle_add_local_once(move || {
                    let next_file = gio::File::for_path(path);
                    load_video(&next_file, &ui_idle, &st_idle);
                });
            } else {
                update_play_icon(&ui_clone.play_btn, false);
            }
        });
    }

    // Surface playback errors to the user via OSD
    {
        let st = state.clone();
        let ui_clone = ui.clone();
        media.connect_error_notify(move |m| {
            if !is_current_media(&st, m) {
                return;
            }
            if let Some(err) = m.error() {
                update_play_icon(&ui_clone.play_btn, false);
                show_osd(&ui_clone.osd_label, &st, &format!("Playback error: {err}"));
            }
        });
    }

    ui.picture.set_paintable(Some(&media));
    ui.stage_stack.set_visible_child_name("video");
    update_play_icon(&ui.play_btn, true);
    media.play();
}

fn open_files(files: &[gio::File], ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    if files.is_empty() {
        return;
    }

    let local_paths: Vec<PathBuf> = files.iter().filter_map(|f| f.path()).collect();
    if let Some((playlist, idx)) = build_playlist_from_paths(&local_paths) {
        let target_path = playlist[idx].clone();
        {
            let mut st = state.borrow_mut();
            st.playlist = playlist;
            st.current_index = idx;
        }
        let target_file = gio::File::for_path(target_path);
        load_video(&target_file, ui, state);
    } else if let Some(first) = files.first() {
        {
            let mut st = state.borrow_mut();
            st.playlist.clear();
            st.current_index = 0;
        }
        load_video(first, ui, state);
    }

    ui.window.present();
}

fn take_screenshot(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let media = match state.borrow().media_file.clone() {
        Some(m) => m,
        None => return,
    };

    let width = media.intrinsic_width() as f64;
    let height = media.intrinsic_height() as f64;
    if width <= 0.0 || height <= 0.0 {
        show_osd(&ui.osd_label, state, "No video frame available");
        return;
    }

    let Some(renderer) = ui.window.native().and_then(|n| n.renderer()) else {
        show_osd(&ui.osd_label, state, "Screenshot failed");
        return;
    };

    let snapshot = Snapshot::new();
    media.snapshot(&snapshot, width, height);
    let Some(node) = snapshot.to_node() else {
        show_osd(&ui.osd_label, state, "Screenshot failed");
        return;
    };

    let texture = renderer.render_texture(&node, None);
    let bytes = texture.save_to_png_bytes();

    let mut dir = glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(|| PathBuf::from("."));
    dir.push("Screenshots");

    let osd_weak = ui.osd_label.downgrade();
    let state_weak = Rc::downgrade(state);

    glib::MainContext::default().spawn_local(async move {
        let write_result = gio::spawn_blocking(move || -> std::io::Result<String> {
            fs::create_dir_all(&dir)?;
            let out_path = unique_screenshot_path(&dir);
            fs::write(&out_path, bytes.as_ref())?;
            let filename = out_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| String::from("screenshot.png"));
            Ok(filename)
        })
        .await;

        if let (Some(osd), Some(st)) = (osd_weak.upgrade(), state_weak.upgrade()) {
            match write_result {
                Ok(Ok(filename)) => {
                    show_osd(&osd, &st, &format!("Saved screenshot: {filename}"));
                }
                _ => {
                    show_osd(&osd, &st, "Screenshot failed");
                }
            }
        }
    });
}

fn toggle_pip(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>, enable: bool) {
    if state.borrow().is_pip == enable {
        return;
    }

    if enable {
        let is_maximized = ui.window.is_maximized();
        let is_fullscreen = ui.window.is_fullscreen();
        let prev_size = if !is_maximized && !is_fullscreen {
            let (w, h) = (ui.window.width(), ui.window.height());
            if w > 0 && h > 0 {
                Some((w, h))
            } else {
                None
            }
        } else {
            None
        };

        {
            let mut st = state.borrow_mut();
            st.is_pip = true;
            if prev_size.is_some() {
                st.pip_restore_size = prev_size;
            }
        }

        ui.header.set_visible(false);
        ui.controls_box.set_visible(false);
        ui.exit_pip_btn.set_visible(true);
        if !ui.pip_btn.is_active() {
            ui.pip_btn.set_active(true);
        }

        if is_fullscreen {
            ui.window.unfullscreen();
        }
        if is_maximized {
            ui.window.unmaximize();
        }
        ui.window.set_default_size(PIP_WIDTH, PIP_HEIGHT);
    } else {
        let restore_size = {
            let mut st = state.borrow_mut();
            st.is_pip = false;
            st.pip_restore_size
                .take()
                .unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT))
        };

        ui.header.set_visible(true);
        ui.controls_box.set_visible(true);
        ui.exit_pip_btn.set_visible(false);
        if ui.pip_btn.is_active() {
            ui.pip_btn.set_active(false);
        }
        ui.window.set_default_size(restore_size.0, restore_size.1);
    }
}

fn step_playlist(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>, delta: isize) {
    let next_path = {
        let mut st = state.borrow_mut();
        let Some(next_idx) = step_index(st.current_index, st.playlist.len(), delta) else {
            return;
        };
        st.current_index = next_idx;
        st.playlist[next_idx].clone()
    };
    let file = gio::File::for_path(next_path);
    load_video(&file, ui, state);
}

fn build_ui(
    app: &Application,
    initial_files: &[gio::File],
    open_handler: &Rc<RefCell<Option<OpenFilesCallback>>>,
) {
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
        .default_width(DEFAULT_WIDTH)
        .default_height(DEFAULT_HEIGHT)
        .titlebar(&header)
        .child(&overlay)
        .build();

    let ui = PlayerUi {
        window: window.clone(),
        header: header.clone(),
        controls_box: controls_box.clone(),
        picture: picture.clone(),
        stage_stack: stage_stack.clone(),
        play_btn: play_btn.clone(),
        loop_btn: loop_btn.clone(),
        mute_btn: mute_btn.clone(),
        pip_btn: pip_btn.clone(),
        exit_pip_btn: exit_pip_btn.clone(),
        vol_scale: vol_scale.clone(),
        seek_scale: seek_scale.clone(),
        time_label: time_label.clone(),
        osd_label: osd_label.clone(),
    };

    // Register single-window open callback for subsequent `connect_open` calls
    {
        let ui_open = ui.clone();
        let st_open = state.clone();
        *open_handler.borrow_mut() = Some(Rc::new(move |files: &[gio::File]| {
            open_files(files, &ui_open, &st_open);
        }));
    }

    // Open file dialog
    {
        let ui_open = ui.clone();
        let st_open = state.clone();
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

            let ui_i = ui_open.clone();
            let st_i = st_open.clone();
            dialog.open(Some(&ui_open.window), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    open_files(&[file], &ui_i, &st_i);
                }
            });
        });
    }

    // Play / Pause
    {
        let st = state.clone();
        let play_b = play_btn.clone();
        play_btn.connect_clicked(move |_| toggle_play_pause(&play_b, &st));
    }

    // Stop
    {
        let st = state.clone();
        let ui_stop = ui.clone();
        stop_btn.connect_clicked(move |_| {
            let media = st.borrow().media_file.clone();
            if let Some(media) = media {
                media.pause();
                media.seek(0);
                update_play_icon(&ui_stop.play_btn, false);
                set_seek_value(&ui_stop.seek_scale, &st, 0.0);
                let dur = media.duration();
                if dur > 0 {
                    ui_stop
                        .time_label
                        .set_text(&format!("00:00 / {}", format_time(dur)));
                } else {
                    ui_stop.time_label.set_text("00:00 / 00:00");
                }
            }
        });
    }

    // Seek -10s / +10s
    {
        let st = state.clone();
        back_btn.connect_clicked(move |_| seek_relative(&st, -SEEK_STEP_US));
    }
    {
        let st = state.clone();
        fwd_btn.connect_clicked(move |_| seek_relative(&st, SEEK_STEP_US));
    }

    // Next / Prev
    {
        let ui_next = ui.clone();
        let st_next = state.clone();
        next_btn.connect_clicked(move |_| step_playlist(&ui_next, &st_next, 1));
    }
    {
        let ui_prev = ui.clone();
        let st_prev = state.clone();
        prev_btn.connect_clicked(move |_| step_playlist(&ui_prev, &st_prev, -1));
    }

    // Fullscreen button
    {
        let ui_full = ui.clone();
        let st_full = state.clone();
        full_btn.connect_clicked(move |_| toggle_fullscreen(&ui_full, &st_full));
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
            if let Some(media) = st.borrow().media_file.clone() {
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
        let ui_shot = ui.clone();
        let st_shot = state.clone();
        shot_btn.connect_clicked(move |_| take_screenshot(&ui_shot, &st_shot));
    }
    {
        let ui_pip = ui.clone();
        let st_pip = state.clone();
        pip_btn.connect_toggled(move |btn| toggle_pip(&ui_pip, &st_pip, btn.is_active()));
    }
    {
        let ui_exit = ui.clone();
        let st_exit = state.clone();
        exit_pip_btn.connect_clicked(move |_| toggle_pip(&ui_exit, &st_exit, false));
    }

    // Drag-and-drop (supports single or multiple dropped files)
    {
        let drop_target = DropTarget::new(FileList::static_type(), DragAction::COPY);
        let ui_drop = ui.clone();
        let st_drop = state.clone();
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(file_list) = value.get::<FileList>() {
                let files = file_list.files();
                if !files.is_empty() {
                    open_files(&files, &ui_drop, &st_drop);
                    return true;
                }
            }
            false
        });
        window.add_controller(drop_target);
    }

    // Capture-phase keyboard shortcuts so focused buttons/sliders never swallow Space or arrows
    {
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);

        let ui_key = ui.clone();
        let st_key = state.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, _| match key {
            Key::space => {
                toggle_play_pause(&ui_key.play_btn, &st_key);
                Propagation::Stop
            }
            Key::n | Key::N => {
                step_playlist(&ui_key, &st_key, 1);
                Propagation::Stop
            }
            Key::p | Key::P => {
                step_playlist(&ui_key, &st_key, -1);
                Propagation::Stop
            }
            Key::s | Key::S => {
                take_screenshot(&ui_key, &st_key);
                Propagation::Stop
            }
            Key::i | Key::I => {
                let next_pip = !st_key.borrow().is_pip;
                toggle_pip(&ui_key, &st_key, next_pip);
                Propagation::Stop
            }
            Key::f | Key::F | Key::F11 => {
                toggle_fullscreen(&ui_key, &st_key);
                Propagation::Stop
            }
            Key::Escape => {
                if st_key.borrow().is_pip {
                    toggle_pip(&ui_key, &st_key, false);
                    Propagation::Stop
                } else if ui_key.window.is_fullscreen() {
                    ui_key.window.unfullscreen();
                    Propagation::Stop
                } else {
                    Propagation::Proceed
                }
            }
            Key::Right => {
                seek_relative(&st_key, SEEK_STEP_US);
                Propagation::Stop
            }
            Key::Left => {
                seek_relative(&st_key, -SEEK_STEP_US);
                Propagation::Stop
            }
            Key::Up => {
                ui_key
                    .vol_scale
                    .set_value((ui_key.vol_scale.value() + 0.1).min(1.0));
                Propagation::Stop
            }
            Key::Down => {
                ui_key
                    .vol_scale
                    .set_value((ui_key.vol_scale.value() - 0.1).max(0.0));
                Propagation::Stop
            }
            Key::m | Key::M => {
                ui_key.mute_btn.set_active(!ui_key.mute_btn.is_active());
                Propagation::Stop
            }
            _ => Propagation::Proceed,
        });
        window.add_controller(key_ctrl);
    }

    // Periodic UI sync with weak reference guards
    {
        let st_weak = Rc::downgrade(&state);
        let seek_weak = seek_scale.downgrade();
        let time_weak = time_label.downgrade();
        let win_weak = window.downgrade();
        let source_id = glib::timeout_add_local(Duration::from_millis(250), move || {
            let Some(_win) = win_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let (Some(st), Some(seek_s), Some(time_l)) =
                (st_weak.upgrade(), seek_weak.upgrade(), time_weak.upgrade())
            else {
                return glib::ControlFlow::Break;
            };
            let media_opt = st.borrow().media_file.clone();
            if let Some(media) = media_opt {
                let cur = media.timestamp();
                let dur = media.duration();
                if dur > 0 {
                    set_seek_value(&seek_s, &st, (cur as f64 / dur as f64) * 1000.0);
                    time_l.set_text(&format!("{} / {}", format_time(cur), format_time(dur)));
                } else {
                    set_seek_value(&seek_s, &st, 0.0);
                    let dur_str = if cur > 0 { "--:--" } else { "00:00" };
                    time_l.set_text(&format!("{} / {}", format_time(cur), dur_str));
                }
            }
            glib::ControlFlow::Continue
        });
        state.borrow_mut().sync_timeout = Some(source_id);
    }

    // Clean up timers, active media, and open callback on window close
    {
        let st_close = state.clone();
        let open_ref = open_handler.clone();
        window.connect_close_request(move |_| {
            *open_ref.borrow_mut() = None;
            let mut st = st_close.borrow_mut();
            if let Some(id) = st.osd_timeout.take() {
                id.remove();
            }
            if let Some(id) = st.sync_timeout.take() {
                id.remove();
            }
            if let Some(media) = st.media_file.take() {
                media.pause();
                media.clear();
            }
            Propagation::Proceed
        });
    }

    if !initial_files.is_empty() {
        open_files(initial_files, &ui, &state);
    }

    window.present();
}
