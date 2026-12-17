mod mpv;
mod utils;

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::gdk::{Display, DragAction, FileList, Key, Texture, Toplevel};
use gtk4::glib::{self, Propagation};
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CheckButton, CssProvider,
    DropTarget, EventControllerKey, EventControllerMotion, EventSequenceState, FileChooserAction,
    FileChooserNative, FileFilter, GLArea, GestureClick, GestureDrag, HeaderBar, Image, Label,
    MenuButton, Orientation, Overlay, Popover, PropagationPhase, ResponseType, Scale, Separator,
    ToggleButton, gio,
};

use mpv::{MpvEvent, MpvPlayer, ensure_c_numeric_locale};
use utils::{
    ClickZone, PLAYBACK_SPEEDS, PositionStore, TrackInfo, TrackKind, build_playlist_from_paths,
    classify_click_zone, cycle_track_id, find_matching_subtitles, format_speed, format_time,
    format_track_label, should_resume_position, should_reveal_on_motion, step_index, step_speed,
    unique_screenshot_path,
};

const APP_ID: &str = "org.susi.Player";
const APP_NAME: &str = "Susi";
const SEEK_STEP_SECS: f64 = 10.0;
const DEFAULT_WIDTH: i32 = 980;
const DEFAULT_HEIGHT: i32 = 580;
const PIP_WIDTH: i32 = 420;
const PIP_HEIGHT: i32 = 236;
const CLICK_DEBOUNCE_MS: u64 = 250;
const HUD_HIDE_DELAY_SECS: f64 = 2.5;
const POSITION_SAVE_INTERVAL_SECS: u64 = 5;
const PIP_DRAG_THRESHOLD_PX: f64 = 6.0;
const EMPTY_LOGO_PNG: &[u8] = include_bytes!("../assets/susi-logo-256.png");

// Astryx Design System (Dark Token Scale) translated to GTK4 CSS:
// - Surfaces: body #111112 -> surface/card #1F1F22 -> popover #28292C
// - Accent: #0171E3 (hover #2694FE, muted rgba(0,130,251,0.25))
// - Text/Icon: primary #DFE2E5, secondary #B0B5BB, disabled #6F747C
// - Shape: concentric 12px container -> 8px element -> 9999px pill
// - Spacing: 4px base scale (4, 6, 8, 12, 16, 24)
const APP_CSS: &str = r#"
window.susi-window {
    background-color: #111112;
    color: #DFE2E5;
}

headerbar.susi-header {
    background-color: #111112;
    color: #DFE2E5;
    border-bottom: 1px solid rgba(242, 244, 246, 0.10);
    box-shadow: none;
    padding: 4px 12px;
    min-height: 44px;
}

headerbar.susi-header .title {
    color: #DFE2E5;
    font-size: 13px;
    font-weight: 600;
}

headerbar.susi-header button,
headerbar.susi-header togglebutton {
    color: #DFE2E5;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 8px;
    min-width: 32px;
    min-height: 32px;
    padding: 0 6px;
}

headerbar.susi-header button:hover,
headerbar.susi-header togglebutton:hover {
    background-color: rgba(255, 255, 255, 0.05);
}

headerbar.susi-header button:active,
headerbar.susi-header togglebutton:active {
    background-color: rgba(255, 255, 255, 0.10);
}

headerbar.susi-header togglebutton:checked {
    background-color: rgba(0, 130, 251, 0.25);
    color: #3E9EFB;
    border-color: rgba(38, 148, 254, 0.35);
}

.video-stage {
    background-color: #111112;
}

.empty-state {
    color: #B0B5BB;
}

.empty-logo {
    opacity: 0.88;
}

.empty-heading {
    color: #DFE2E5;
    font-size: 22px;
    font-weight: 700;
}

.empty-subtitle {
    color: #B0B5BB;
    font-size: 13px;
}

.empty-hints {
    color: #6F747C;
    font-size: 12px;
    margin-top: 8px;
}

button.btn-primary {
    background-color: #0171E3;
    color: #FFFFFF;
    border: none;
    border-radius: 8px;
    padding: 8px 16px;
    font-size: 13px;
    font-weight: 600;
}

button.btn-primary:hover {
    background-color: #2694FE;
}

button.btn-primary:active {
    background-color: #0064E0;
}

button:focus-visible,
togglebutton:focus-visible,
menubutton > button:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px rgba(1, 113, 227, 0.50);
}

.control-dock {
    background-color: rgba(31, 31, 34, 0.92);
    border: 1px solid rgba(242, 244, 246, 0.10);
    border-radius: 12px;
    padding: 8px 12px;
    color: #DFE2E5;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.20), 0 2px 12px rgba(0, 0, 0, 0.25);
}

.control-dock button,
.control-dock togglebutton,
.control-dock menubutton > button {
    color: #DFE2E5;
    background: transparent;
    border: none;
    border-radius: 8px;
    min-width: 32px;
    min-height: 32px;
    padding: 0 4px;
}

.control-dock button:hover,
.control-dock togglebutton:hover,
.control-dock menubutton > button:hover {
    background-color: rgba(255, 255, 255, 0.05);
}

.control-dock button:active,
.control-dock togglebutton:active,
.control-dock menubutton > button:active {
    background-color: rgba(255, 255, 255, 0.10);
}

.control-dock togglebutton:checked {
    background-color: rgba(0, 130, 251, 0.25);
    color: #3E9EFB;
}

.control-dock button:disabled,
.control-dock menubutton > button:disabled {
    color: #6F747C;
}

.control-dock button.play-primary {
    background-color: #0171E3;
    color: #FFFFFF;
    border-radius: 9999px;
    min-width: 36px;
    min-height: 36px;
}

.control-dock button.play-primary:hover {
    background-color: #2694FE;
}

.control-dock button.play-primary:active {
    background-color: #0064E0;
}

.speed-btn > button {
    background-color: rgba(255, 255, 255, 0.05);
    color: #DFE2E5;
    padding: 0 8px;
    font-size: 12px;
    font-weight: 600;
    font-feature-settings: "tnum";
}

.time-label {
    font-size: 12px;
    font-feature-settings: "tnum";
    color: #B0B5BB;
    margin-left: 8px;
}

scale.susi-slider trough {
    background-color: #5A5E66;
    border-radius: 9999px;
    min-height: 4px;
}

scale.susi-slider highlight {
    background-color: #0171E3;
    border-radius: 9999px;
}

scale.susi-slider slider {
    background-color: #FFFFFF;
    border: 1px solid rgba(0, 0, 0, 0.30);
    border-radius: 9999px;
    min-width: 12px;
    min-height: 12px;
    margin: -4px 0;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25);
}

scale.susi-slider:hover slider {
    min-width: 14px;
    min-height: 14px;
    margin: -5px 0;
    box-shadow: 0 0 0 2px rgba(1, 113, 227, 0.35);
}

.osd-badge {
    background-color: rgba(40, 41, 44, 0.94);
    color: #DFE2E5;
    border: 1px solid rgba(242, 244, 246, 0.14);
    border-radius: 9999px;
    padding: 6px 14px;
    font-size: 12px;
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.20), 0 2px 12px rgba(0, 0, 0, 0.25);
}

popover.susi-popover > contents {
    background-color: #28292C;
    color: #DFE2E5;
    border: 1px solid rgba(242, 244, 246, 0.12);
    border-radius: 12px;
    padding: 6px;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.20), 0 2px 12px rgba(0, 0, 0, 0.25);
}

.track-menu-box {
    padding: 4px;
    min-width: 220px;
}

.menu-section-title {
    color: #B0B5BB;
    font-size: 11px;
    font-weight: 600;
    padding: 4px 8px;
}

.track-menu-box checkbutton,
.track-menu-box button {
    border-radius: 8px;
    padding: 6px 8px;
    color: #DFE2E5;
}

.track-menu-box checkbutton:hover,
.track-menu-box button:hover {
    background-color: rgba(255, 255, 255, 0.05);
}
"#;

type OpenFilesCallback = Rc<dyn Fn(&[gio::File])>;

struct PlayerState {
    mpv: Option<Rc<MpvPlayer>>,
    render_failed: bool,
    pending_files: Vec<gio::File>,
    playlist: Vec<PathBuf>,
    current_index: usize,
    current_path: Option<PathBuf>,
    current_uri_or_path: Option<String>,
    pending_subs: Vec<PathBuf>,
    pending_seek: Option<f64>,
    has_video: bool,
    file_loaded: bool,
    at_eof: bool,
    last_duration: f64,
    is_paused: bool,
    is_pip: bool,
    pip_restore_size: Option<(i32, i32)>,
    pip_dragging: bool,
    updating_seek: bool,
    current_speed: f64,
    positions: PositionStore,
    positions_path: PathBuf,
    last_position_save: Instant,
    hud_visible: bool,
    last_pointer_pos: Option<(f64, f64)>,
    last_hud_hide: Option<Instant>,
    last_motion: Instant,
    osd_timeout: Option<glib::SourceId>,
    click_timeout: Option<glib::SourceId>,
    sync_timeout: Option<glib::SourceId>,
}

impl PlayerState {
    fn new(positions_path: PathBuf) -> Self {
        let positions = PositionStore::load(&positions_path);
        let now = Instant::now();
        Self {
            mpv: None,
            render_failed: false,
            pending_files: Vec::new(),
            playlist: Vec::new(),
            current_index: 0,
            current_path: None,
            current_uri_or_path: None,
            pending_subs: Vec::new(),
            pending_seek: None,
            has_video: false,
            file_loaded: false,
            at_eof: false,
            last_duration: 0.0,
            is_paused: true,
            is_pip: false,
            pip_restore_size: None,
            pip_dragging: false,
            updating_seek: false,
            current_speed: 1.0,
            positions,
            positions_path,
            last_position_save: now,
            hud_visible: true,
            last_pointer_pos: None,
            last_hud_hide: None,
            last_motion: now,
            osd_timeout: None,
            click_timeout: None,
            sync_timeout: None,
        }
    }
}

#[derive(Clone)]
struct PlayerUi {
    window: ApplicationWindow,
    header: HeaderBar,
    controls_box: GtkBox,
    empty_overlay: GtkBox,
    gl_area: GLArea,
    play_btn: Button,
    loop_btn: ToggleButton,
    mute_btn: ToggleButton,
    pip_btn: ToggleButton,
    exit_pip_btn: Button,
    audio_menu_btn: MenuButton,
    sub_menu_btn: MenuButton,
    speed_menu_btn: MenuButton,
    vol_scale: Scale,
    seek_scale: Scale,
    time_label: Label,
    osd_label: Label,
}

fn default_positions_path() -> PathBuf {
    let data_dir = glib::user_data_dir();
    let susi_path = data_dir.join("susi").join("positions.tsv");
    if !susi_path.exists() {
        let legacy_path = data_dir.join("fedora-player").join("positions.tsv");
        if legacy_path.exists() {
            if let Some(parent) = susi_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(&legacy_path, &susi_path);
        }
    }
    susi_path
}

fn load_embedded_logo_texture() -> Option<Texture> {
    let bytes = glib::Bytes::from_static(EMPTY_LOGO_PNG);
    Texture::from_bytes(&bytes).ok()
}

#[allow(deprecated)]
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
    ensure_c_numeric_locale();

    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    let open_handler: Rc<RefCell<Option<OpenFilesCallback>>> = Rc::new(RefCell::new(None));

    app.connect_startup(|_| {
        ensure_c_numeric_locale();
        load_css();
        gtk4::Window::set_default_icon_name(APP_ID);
    });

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

fn cancel_pending_click(state: &Rc<RefCell<PlayerState>>) {
    if let Some(id) = state.borrow_mut().click_timeout.take() {
        id.remove();
    }
}

fn is_any_popover_open(ui: &PlayerUi) -> bool {
    [&ui.audio_menu_btn, &ui.sub_menu_btn, &ui.speed_menu_btn]
        .iter()
        .any(|btn| btn.popover().is_some_and(|p| p.is_visible()))
}

fn popdown_all_menus(ui: &PlayerUi) {
    for btn in [&ui.audio_menu_btn, &ui.sub_menu_btn, &ui.speed_menu_btn] {
        if let Some(popover) = btn.popover() {
            popover.popdown();
        }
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

fn set_hud_visible(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>, visible: bool) {
    let (is_pip, already_visible) = {
        let st = state.borrow();
        (st.is_pip, st.hud_visible)
    };

    if is_pip {
        {
            let mut st = state.borrow_mut();
            st.hud_visible = visible;
            if !visible {
                st.last_hud_hide = Some(Instant::now());
            }
        }
        ui.exit_pip_btn.set_visible(visible);
        ui.controls_box.set_visible(false);
        ui.gl_area.set_cursor_from_name(None);
        return;
    }

    if already_visible == visible {
        return;
    }
    {
        let mut st = state.borrow_mut();
        st.hud_visible = visible;
        if !visible {
            st.last_hud_hide = Some(Instant::now());
        }
    }

    ui.controls_box.set_visible(visible);
    ui.gl_area
        .set_cursor_from_name(if visible { None } else { Some("none") });
}

fn reveal_hud(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    state.borrow_mut().last_motion = Instant::now();
    set_hud_visible(ui, state, true);
}

fn save_current_position(state: &Rc<RefCell<PlayerState>>, force_eof: bool) {
    let (path, file_loaded, at_eof, last_duration, mpv) = {
        let st = state.borrow();
        (
            st.current_path.clone(),
            st.file_loaded,
            st.at_eof,
            st.last_duration,
            st.mpv.clone(),
        )
    };
    let Some(path) = path else {
        return;
    };
    if force_eof {
        let dur = last_duration.max(1.0);
        let mut st = state.borrow_mut();
        st.positions.record(&path, dur, dur);
        st.last_position_save = Instant::now();
        let _ = st.positions.save(&st.positions_path);
        return;
    }
    if !file_loaded || at_eof {
        return;
    }
    let Some(mpv) = mpv else {
        return;
    };
    let (pos, dur) = (mpv.position(), mpv.duration());
    let mut st = state.borrow_mut();
    st.positions.record(&path, pos, dur);
    st.last_position_save = Instant::now();
    let _ = st.positions.save(&st.positions_path);
}

fn apply_audio_volume_and_speed(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let (mpv, speed) = {
        let st = state.borrow();
        (st.mpv.clone(), st.current_speed)
    };
    if let Some(mpv) = mpv {
        mpv.set_loop_file(ui.loop_btn.is_active());
        mpv.set_volume(ui.vol_scale.value());
        mpv.set_muted(ui.mute_btn.is_active());
        mpv.set_speed(speed);
    }
}

fn load_video_with_seek(
    file: &gio::File,
    ui: &PlayerUi,
    state: &Rc<RefCell<PlayerState>>,
    initial_seek: Option<f64>,
) {
    save_current_position(state, false);

    let local_path = file.path();
    let uri_or_path = local_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.uri().to_string());

    if let Some(name) = local_path
        .as_ref()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| file.basename().map(|b| b.to_string_lossy().into_owned()))
    {
        ui.window.set_title(Some(&format!("{name} — {APP_NAME}")));
    }

    let pending_subs = local_path
        .as_deref()
        .map(find_matching_subtitles)
        .unwrap_or_default();

    set_seek_value(&ui.seek_scale, state, 0.0);
    ui.time_label.set_text("00:00 / 00:00");

    let mpv = {
        let mut st = state.borrow_mut();
        st.current_path = local_path;
        st.current_uri_or_path = Some(uri_or_path.clone());
        st.pending_subs = pending_subs;
        st.pending_seek = initial_seek;
        st.file_loaded = false;
        st.at_eof = false;
        st.last_duration = 0.0;
        st.mpv.clone()
    };
    let load_result = match mpv.as_ref() {
        Some(mpv) => {
            mpv.reset_tracks_to_auto();
            mpv.load_file(&uri_or_path)
        }
        None => Err("Playback engine unavailable".into()),
    };

    if let Err(err) = load_result {
        {
            let mut st = state.borrow_mut();
            st.has_video = false;
            st.is_paused = true;
            st.pending_subs.clear();
            st.pending_seek = None;
        }
        show_osd(&ui.osd_label, state, &format!("Load error: {err}"));
        update_play_icon(&ui.play_btn, false);
        return;
    }

    {
        let mut st = state.borrow_mut();
        st.has_video = true;
        st.is_paused = false;
    }

    apply_audio_volume_and_speed(ui, state);
    if let Some(mpv) = mpv {
        mpv.set_paused(false);
    }

    ui.empty_overlay.set_visible(false);
    ui.audio_menu_btn.set_sensitive(true);
    ui.sub_menu_btn.set_sensitive(true);
    update_play_icon(&ui.play_btn, true);
    reveal_hud(ui, state);
    ui.gl_area.queue_render();
}

fn load_video(file: &gio::File, ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    load_video_with_seek(file, ui, state, None);
}

fn open_files(files: &[gio::File], ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    if files.is_empty() {
        return;
    }

    // libmpv's render context must exist before loadfile starts vo=libmpv.
    let should_defer = {
        let st = state.borrow();
        !st.render_failed
            && st
                .mpv
                .as_ref()
                .is_some_and(|m| !m.has_render_context())
    };
    if should_defer {
        state.borrow_mut().pending_files = files.to_vec();
        ui.window.present();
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

fn reload_current_video(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>, seek_to: Option<f64>) {
    let target_file = {
        let st = state.borrow();
        if let Some(ref path) = st.current_path {
            Some(gio::File::for_path(path))
        } else {
            st.current_uri_or_path
                .as_deref()
                .map(gio::File::for_uri)
        }
    };
    if let Some(file) = target_file {
        load_video_with_seek(&file, ui, state, seek_to);
    }
}

fn toggle_play_pause(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let (has_video, at_eof) = {
        let st = state.borrow();
        (st.has_video, st.at_eof)
    };
    if !has_video {
        return;
    }
    if at_eof {
        reload_current_video(ui, state, None);
        return;
    }

    let Some(mpv) = state.borrow().mpv.clone() else {
        return;
    };
    let next_paused = !mpv.is_paused();
    mpv.set_paused(next_paused);
    state.borrow_mut().is_paused = next_paused;
    update_play_icon(&ui.play_btn, !next_paused);
    if next_paused {
        save_current_position(state, false);
        reveal_hud(ui, state);
    } else {
        state.borrow_mut().last_motion = Instant::now();
    }
}

fn seek_relative(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>, delta_secs: f64, show_badge: bool) {
    let (has_video, at_eof, last_dur) = {
        let st = state.borrow();
        (st.has_video, st.at_eof, st.last_duration)
    };
    if !has_video {
        return;
    }

    if at_eof {
        if delta_secs < 0.0 && last_dur > 0.0 {
            let target = (last_dur + delta_secs).max(0.0);
            reload_current_video(ui, state, Some(target));
        }
    } else if let Some(mpv) = state.borrow().mpv.clone() {
        mpv.seek_relative(delta_secs);
    }

    if show_badge {
        let text = if delta_secs < 0.0 {
            format!("{delta_secs:.0}s")
        } else {
            format!("+{delta_secs:.0}s")
        };
        show_osd(&ui.osd_label, state, &text);
    }
    ui.gl_area.queue_render();
}

fn set_speed(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>, speed: f64) {
    let clamped = speed.clamp(0.25, 2.0);
    let mpv = {
        let mut st = state.borrow_mut();
        st.current_speed = clamped;
        st.mpv.clone()
    };
    if let Some(mpv) = mpv {
        mpv.set_speed(clamped);
    }
    let label = format_speed(clamped);
    ui.speed_menu_btn.set_label(&label);
    show_osd(&ui.osd_label, state, &format!("Speed: {label}"));
}

fn cycle_audio_track(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let mpv = state.borrow().mpv.clone();
    let tracks: Vec<TrackInfo> = mpv
        .as_ref()
        .map(|m| {
            m.tracks()
                .into_iter()
                .filter(|t| t.kind == TrackKind::Audio)
                .collect()
        })
        .unwrap_or_default();

    let ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
    let current = tracks.iter().find(|t| t.selected).map(|t| t.id);
    let Some(next_id) = cycle_track_id(&ids, current, false) else {
        show_osd(&ui.osd_label, state, "No audio tracks");
        return;
    };
    if let Some(mpv) = mpv {
        mpv.set_audio_track(next_id);
    }
    let label = tracks
        .iter()
        .find(|t| t.id == next_id)
        .map(format_track_label)
        .unwrap_or_else(|| format!("Track {next_id}"));
    show_osd(&ui.osd_label, state, &format!("Audio: {label}"));
}

fn cycle_subtitle_track(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let mpv = state.borrow().mpv.clone();
    let tracks: Vec<TrackInfo> = mpv
        .as_ref()
        .map(|m| {
            m.tracks()
                .into_iter()
                .filter(|t| t.kind == TrackKind::Subtitle)
                .collect()
        })
        .unwrap_or_default();

    if tracks.is_empty() {
        show_osd(&ui.osd_label, state, "No subtitle tracks");
        return;
    }
    let ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
    let current = tracks.iter().find(|t| t.selected).map(|t| t.id);
    let next_id = cycle_track_id(&ids, current, true);
    if let Some(mpv) = mpv {
        mpv.set_subtitle_track(next_id);
    }
    let msg = match next_id {
        None => "Subtitles: Off".to_string(),
        Some(id) => {
            let label = tracks
                .iter()
                .find(|t| t.id == id)
                .map(format_track_label)
                .unwrap_or_else(|| format!("Track {id}"));
            format!("Subtitles: {label}")
        }
    };
    show_osd(&ui.osd_label, state, &msg);
}

fn attach_popover_motion_reset(popover: &Popover, state: &Rc<RefCell<PlayerState>>) {
    let st_close = state.clone();
    popover.connect_closed(move |_| {
        st_close.borrow_mut().last_motion = Instant::now();
    });
}

fn build_audio_popover(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) -> Popover {
    let container = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(4)
        .css_classes(["track-menu-box"])
        .build();

    let heading = Label::builder()
        .label("Audio Track")
        .halign(Align::Start)
        .css_classes(["menu-section-title"])
        .build();
    container.append(&heading);
    container.append(&Separator::new(Orientation::Horizontal));

    let popover = Popover::builder()
        .child(&container)
        .css_classes(["susi-popover"])
        .build();
    attach_popover_motion_reset(&popover, state);

    let mpv = state.borrow().mpv.clone();
    let tracks: Vec<TrackInfo> = mpv
        .as_ref()
        .map(|m| {
            m.tracks()
                .into_iter()
                .filter(|t| t.kind == TrackKind::Audio)
                .collect()
        })
        .unwrap_or_default();

    if tracks.is_empty() {
        container.append(&Label::new(Some("No audio tracks")));
        return popover;
    }

    let mut group_head: Option<CheckButton> = None;
    for track in tracks {
        let label = format_track_label(&track);
        let btn = CheckButton::with_label(&label);
        if let Some(ref head) = group_head {
            btn.set_group(Some(head));
        } else {
            group_head = Some(btn.clone());
        }
        btn.set_active(track.selected);

        let st = state.clone();
        let ui_c = ui.clone();
        let pop_c = popover.clone();
        let track_id = track.id;
        btn.connect_toggled(move |b| {
            if b.is_active() {
                if let Some(mpv) = st.borrow().mpv.clone() {
                    mpv.set_audio_track(track_id);
                }
                show_osd(&ui_c.osd_label, &st, &format!("Audio: {label}"));
                pop_c.popdown();
            }
        });
        container.append(&btn);
    }

    popover
}

#[allow(deprecated)]
fn open_subtitle_dialog(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let filter = FileFilter::new();
    filter.set_name(Some("Subtitle Files"));
    for ext in utils::SUBTITLE_EXTS {
        filter.add_pattern(&format!("*.{ext}"));
        filter.add_pattern(&format!("*.{}", ext.to_ascii_uppercase()));
    }

    let dialog = FileChooserNative::builder()
        .title("Select a Subtitle File")
        .action(FileChooserAction::Open)
        .transient_for(&ui.window)
        .modal(true)
        .build();
    dialog.add_filter(&filter);

    let holder: Rc<RefCell<Option<FileChooserNative>>> = Rc::new(RefCell::new(Some(dialog.clone())));
    let ui_c = ui.clone();
    let st_c = state.clone();
    dialog.connect_response(move |d, resp| {
        if resp == ResponseType::Accept {
            if let Some(path) = d.file().and_then(|f| f.path()) {
                let path_str = path.to_string_lossy().into_owned();
                let mpv = st_c.borrow().mpv.clone();
                let added = mpv
                    .as_ref()
                    .map(|m| m.add_subtitle(&path_str, true))
                    .unwrap_or_else(|| Err("Playback engine unavailable".into()));
                match added {
                    Ok(()) => {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "subtitle".into());
                        show_osd(&ui_c.osd_label, &st_c, &format!("Loaded subtitle: {name}"));
                    }
                    Err(err) => {
                        show_osd(&ui_c.osd_label, &st_c, &format!("Subtitle error: {err}"));
                    }
                }
            }
        }
        *holder.borrow_mut() = None;
    });
    dialog.show();
}

fn build_subtitle_popover(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) -> Popover {
    let container = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(4)
        .css_classes(["track-menu-box"])
        .build();

    let heading = Label::builder()
        .label("Subtitles")
        .halign(Align::Start)
        .css_classes(["menu-section-title"])
        .build();
    container.append(&heading);
    container.append(&Separator::new(Orientation::Horizontal));

    let popover = Popover::builder()
        .child(&container)
        .css_classes(["susi-popover"])
        .build();
    attach_popover_motion_reset(&popover, state);

    let mpv = state.borrow().mpv.clone();
    let tracks: Vec<TrackInfo> = mpv
        .as_ref()
        .map(|m| {
            m.tracks()
                .into_iter()
                .filter(|t| t.kind == TrackKind::Subtitle)
                .collect()
        })
        .unwrap_or_default();

    let any_selected = tracks.iter().any(|t| t.selected);

    let off_btn = CheckButton::with_label("Off");
    off_btn.set_active(!any_selected);
    {
        let st = state.clone();
        let ui_c = ui.clone();
        let pop_c = popover.clone();
        off_btn.connect_toggled(move |b| {
            if b.is_active() {
                if let Some(mpv) = st.borrow().mpv.clone() {
                    mpv.set_subtitle_track(None);
                }
                show_osd(&ui_c.osd_label, &st, "Subtitles: Off");
                pop_c.popdown();
            }
        });
    }
    container.append(&off_btn);

    for track in tracks {
        let label = format_track_label(&track);
        let btn = CheckButton::with_label(&label);
        btn.set_group(Some(&off_btn));
        btn.set_active(track.selected);

        let st = state.clone();
        let ui_c = ui.clone();
        let pop_c = popover.clone();
        let track_id = track.id;
        btn.connect_toggled(move |b| {
            if b.is_active() {
                if let Some(mpv) = st.borrow().mpv.clone() {
                    mpv.set_subtitle_track(Some(track_id));
                }
                show_osd(&ui_c.osd_label, &st, &format!("Subtitles: {label}"));
                pop_c.popdown();
            }
        });
        container.append(&btn);
    }

    container.append(&Separator::new(Orientation::Horizontal));

    let load_btn = Button::builder()
        .label("Load Subtitle File…")
        .css_classes(["flat"])
        .build();
    {
        let ui_c = ui.clone();
        let st_c = state.clone();
        let pop_c = popover.clone();
        load_btn.connect_clicked(move |_| {
            pop_c.popdown();
            open_subtitle_dialog(&ui_c, &st_c);
        });
    }
    container.append(&load_btn);

    popover
}

fn build_speed_popover(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) -> Popover {
    let container = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(4)
        .css_classes(["track-menu-box"])
        .build();

    let heading = Label::builder()
        .label("Playback Speed")
        .halign(Align::Start)
        .css_classes(["menu-section-title"])
        .build();
    container.append(&heading);
    container.append(&Separator::new(Orientation::Horizontal));

    let popover = Popover::builder()
        .child(&container)
        .css_classes(["susi-popover"])
        .build();
    attach_popover_motion_reset(&popover, state);

    let current_speed = state.borrow().current_speed;
    let mut group_head: Option<CheckButton> = None;

    for &speed in PLAYBACK_SPEEDS {
        let label = format_speed(speed);
        let btn = CheckButton::with_label(&label);
        if let Some(ref head) = group_head {
            btn.set_group(Some(head));
        } else {
            group_head = Some(btn.clone());
        }
        btn.set_active((current_speed - speed).abs() < 0.01);

        let st = state.clone();
        let ui_c = ui.clone();
        let pop_c = popover.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                set_speed(&ui_c, &st, speed);
                pop_c.popdown();
            }
        });
        container.append(&btn);
    }

    popover
}

fn take_screenshot(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    {
        let st = state.borrow();
        if !st.has_video || st.at_eof {
            return;
        }
    }

    let mut dir = glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(|| PathBuf::from("."));
    dir.push("Screenshots");
    if fs::create_dir_all(&dir).is_err() {
        show_osd(&ui.osd_label, state, "Screenshot failed");
        return;
    }

    let out_path = unique_screenshot_path(&dir);
    let out_str = out_path.to_string_lossy().into_owned();
    let mpv = state.borrow().mpv.clone();
    let result = mpv
        .as_ref()
        .map(|m| m.screenshot_to_file(&out_str))
        .unwrap_or_else(|| Err("Playback engine unavailable".into()));

    match result {
        Ok(()) => {
            let filename = out_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "screenshot.png".into());
            show_osd(&ui.osd_label, state, &format!("Saved screenshot: {filename}"));
        }
        Err(_) => show_osd(&ui.osd_label, state, "Screenshot failed"),
    }
}

fn toggle_pip(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>, enable: bool) {
    if state.borrow().is_pip == enable {
        return;
    }

    if enable {
        popdown_all_menus(ui);
        let is_maximized = ui.window.is_maximized();
        let is_fullscreen = ui.window.is_fullscreen();
        let prev_size = if !is_maximized && !is_fullscreen {
            let (w, h) = (ui.window.width(), ui.window.height());
            if w > 0 && h > 0 { Some((w, h)) } else { None }
        } else {
            None
        };

        {
            let mut st = state.borrow_mut();
            st.is_pip = true;
            st.pip_dragging = false;
            st.hud_visible = true;
            st.last_motion = Instant::now();
            if prev_size.is_some() {
                st.pip_restore_size = prev_size;
            }
        }

        ui.header.set_visible(false);
        ui.controls_box.set_visible(false);
        ui.exit_pip_btn.set_visible(true);
        ui.gl_area.set_cursor_from_name(None);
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
            st.pip_dragging = false;
            st.hud_visible = true;
            st.last_motion = Instant::now();
            st.pip_restore_size
                .take()
                .unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT))
        };

        ui.header.set_visible(!ui.window.is_fullscreen());
        ui.controls_box.set_visible(true);
        ui.exit_pip_btn.set_visible(false);
        ui.gl_area.set_cursor_from_name(None);
        if ui.pip_btn.is_active() {
            ui.pip_btn.set_active(false);
        }
        ui.window.set_default_size(restore_size.0, restore_size.1);
    }
}

fn toggle_fullscreen(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    if ui.window.is_fullscreen() {
        ui.window.unfullscreen();
    } else {
        toggle_pip(ui, state, false);
        ui.window.fullscreen();
    }
    reveal_hud(ui, state);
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

fn handle_file_loaded(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let (mpv, pending_subs, resume_target, duration) = {
        let mut st = state.borrow_mut();
        let mpv = st.mpv.clone();
        let active_path = mpv.as_deref().and_then(MpvPlayer::current_path);
        if st.current_uri_or_path.is_some()
            && active_path.is_some()
            && active_path != st.current_uri_or_path
        {
            return;
        }

        let subs = std::mem::take(&mut st.pending_subs);
        let explicit_seek = st.pending_seek.take();
        let dur = mpv.as_deref().map(MpvPlayer::duration).unwrap_or(0.0);
        st.file_loaded = true;
        st.at_eof = false;
        st.last_duration = dur;

        let target = explicit_seek.or_else(|| {
            st.current_path
                .as_deref()
                .and_then(|p| st.positions.get(p))
                .filter(|&pos| should_resume_position(pos, dur))
        });
        (mpv, subs, target, dur)
    };

    if let Some(mpv) = mpv {
        for sub_path in pending_subs {
            let sub_str = sub_path.to_string_lossy().into_owned();
            let _ = mpv.add_subtitle(&sub_str, false);
        }
        if let Some(pos) = resume_target {
            mpv.seek_absolute(pos);
            let label = format_time((pos * 1_000_000.0) as i64);
            show_osd(&ui.osd_label, state, &format!("Resumed at {label}"));
        }
    }

    if duration > 0.0 {
        ui.time_label.set_text(&format!(
            "00:00 / {}",
            format_time((duration * 1_000_000.0) as i64)
        ));
    }
}

fn handle_mpv_events(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let mpv = state.borrow().mpv.clone();
    let mut events = Vec::new();
    if let Some(mpv) = mpv {
        while let Some(ev) = mpv.poll_event() {
            events.push(ev);
        }
    }

    for ev in events {
        match ev {
            MpvEvent::FileLoaded => {
                handle_file_loaded(ui, state);
            }
            MpvEvent::EndOfFile => {
                save_current_position(state, true);
                let next_path = {
                    let mut st = state.borrow_mut();
                    if st.current_index + 1 < st.playlist.len() {
                        st.current_index += 1;
                        Some(st.playlist[st.current_index].clone())
                    } else {
                        st.is_paused = true;
                        st.file_loaded = false;
                        st.at_eof = true;
                        None
                    }
                };
                if let Some(path) = next_path {
                    let file = gio::File::for_path(path);
                    load_video(&file, ui, state);
                } else {
                    update_play_icon(&ui.play_btn, false);
                    let dur = state.borrow().last_duration;
                    if dur > 0.0 {
                        set_seek_value(&ui.seek_scale, state, 1000.0);
                        let dur_text = format_time((dur * 1_000_000.0) as i64);
                        ui.time_label.set_text(&format!("{dur_text} / {dur_text}"));
                    }
                    reveal_hud(ui, state);
                }
            }
            MpvEvent::Error(err) => {
                {
                    let mut st = state.borrow_mut();
                    st.is_paused = true;
                    st.file_loaded = false;
                }
                update_play_icon(&ui.play_btn, false);
                reveal_hud(ui, state);
                show_osd(&ui.osd_label, state, &format!("Playback error: {err}"));
            }
            MpvEvent::Shutdown => {}
        }
    }
}

#[allow(deprecated)]
fn open_video_dialog(ui: &PlayerUi, state: &Rc<RefCell<PlayerState>>) {
    let filter = FileFilter::new();
    filter.set_name(Some("Video Files"));
    filter.add_mime_type("video/*");

    let dialog = FileChooserNative::builder()
        .title("Select a Video")
        .action(FileChooserAction::Open)
        .select_multiple(true)
        .transient_for(&ui.window)
        .modal(true)
        .build();
    dialog.add_filter(&filter);

    let holder: Rc<RefCell<Option<FileChooserNative>>> = Rc::new(RefCell::new(Some(dialog.clone())));
    let ui_i = ui.clone();
    let st_i = state.clone();
    dialog.connect_response(move |d, resp| {
        if resp == ResponseType::Accept {
            let model = d.files();
            let mut files = Vec::new();
            for i in 0..model.n_items() {
                if let Some(obj) = model.item(i) {
                    if let Ok(file) = obj.downcast::<gio::File>() {
                        files.push(file);
                    }
                }
            }
            if !files.is_empty() {
                open_files(&files, &ui_i, &st_i);
            }
        }
        *holder.borrow_mut() = None;
    });
    dialog.show();
}

fn build_ui(
    app: &Application,
    initial_files: &[gio::File],
    open_handler: &Rc<RefCell<Option<OpenFilesCallback>>>,
) {
    let state = Rc::new(RefCell::new(PlayerState::new(default_positions_path())));

    let init_err = match MpvPlayer::new() {
        Ok(player) => {
            state.borrow_mut().mpv = Some(Rc::new(player));
            None
        }
        Err(err) => Some(err),
    };

    // Empty state placeholder overlaid above GLArea until a video is opened
    let empty_icon = match load_embedded_logo_texture() {
        Some(tex) => Image::builder()
            .paintable(&tex)
            .pixel_size(88)
            .css_classes(["empty-logo"])
            .build(),
        None => Image::builder()
            .icon_name("video-x-generic-symbolic")
            .pixel_size(72)
            .build(),
    };
    let empty_heading = Label::builder()
        .label(APP_NAME)
        .css_classes(["empty-heading"])
        .build();
    let empty_text = match &init_err {
        Some(err) => format!("Unable to start playback engine: {err}"),
        None => "Drop a video or subtitle file here, or open one to play".to_string(),
    };
    let empty_subtitle = Label::builder()
        .label(&empty_text)
        .css_classes(["empty-subtitle"])
        .build();
    let empty_open_btn = Button::builder()
        .label("Open Video")
        .halign(Align::Center)
        .margin_top(4)
        .css_classes(["btn-primary"])
        .build();
    let empty_hints = Label::builder()
        .label("Space Play · A Audio · V Subtitles · I PiP · F Fullscreen")
        .css_classes(["empty-hints"])
        .build();

    let empty_inner = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .halign(Align::Center)
        .valign(Align::Center)
        .css_classes(["empty-state"])
        .build();
    empty_inner.append(&empty_icon);
    empty_inner.append(&empty_heading);
    empty_inner.append(&empty_subtitle);
    if init_err.is_none() {
        empty_inner.append(&empty_open_btn);
        empty_inner.append(&empty_hints);
    }

    let empty_overlay = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .halign(Align::Fill)
        .valign(Align::Fill)
        .css_classes(["video-stage"])
        .build();
    empty_inner.set_vexpand(true);
    empty_overlay.append(&empty_inner);

    // Always-mounted OpenGL video surface driven by libmpv
    let gl_area = GLArea::builder()
        .hexpand(true)
        .vexpand(true)
        .auto_render(false)
        .build();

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

    let header = HeaderBar::builder()
        .css_classes(["susi-header"])
        .build();
    header.pack_start(&open_btn);
    header.pack_end(&loop_btn);
    header.pack_end(&shot_btn);
    header.pack_end(&pip_btn);

    // Floating control dock (Astryx Toolbar surface + concentric spacing)
    let seek_scale = Scale::with_range(Orientation::Horizontal, 0.0, 1000.0, 1.0);
    seek_scale.set_draw_value(false);
    seek_scale.set_hexpand(true);
    seek_scale.add_css_class("susi-slider");

    let prev_btn = Button::builder()
        .icon_name("media-skip-backward-symbolic")
        .tooltip_text("Previous Video (P)")
        .css_classes(["flat"])
        .build();
    let back_btn = Button::builder()
        .icon_name("media-seek-backward-symbolic")
        .tooltip_text("Back 10s (Left / Double-click Left)")
        .css_classes(["flat"])
        .build();
    let play_btn = Button::builder()
        .icon_name("media-playback-start-symbolic")
        .tooltip_text("Play / Pause (Space / Click Video)")
        .css_classes(["play-primary"])
        .build();
    let stop_btn = Button::builder()
        .icon_name("media-playback-stop-symbolic")
        .tooltip_text("Stop")
        .css_classes(["flat"])
        .build();
    let fwd_btn = Button::builder()
        .icon_name("media-seek-forward-symbolic")
        .tooltip_text("Forward 10s (Right / Double-click Right)")
        .css_classes(["flat"])
        .build();
    let next_btn = Button::builder()
        .icon_name("media-skip-forward-symbolic")
        .tooltip_text("Next Video (N)")
        .css_classes(["flat"])
        .build();

    let audio_menu_btn = MenuButton::builder()
        .icon_name("audio-x-generic-symbolic")
        .tooltip_text("Audio Track (A)")
        .sensitive(false)
        .css_classes(["flat"])
        .build();
    let sub_menu_btn = MenuButton::builder()
        .icon_name("media-view-subtitles-symbolic")
        .tooltip_text("Subtitles (V)")
        .sensitive(false)
        .css_classes(["flat"])
        .build();
    let speed_menu_btn = MenuButton::builder()
        .label("1x")
        .tooltip_text("Playback Speed ([ / ])")
        .css_classes(["flat", "speed-btn"])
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
    vol_scale.set_size_request(88, -1);
    vol_scale.add_css_class("susi-slider");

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
    btn_row.append(&audio_menu_btn);
    btn_row.append(&sub_menu_btn);
    btn_row.append(&speed_menu_btn);
    btn_row.append(&mute_btn);
    btn_row.append(&vol_scale);
    btn_row.append(&full_btn);

    let controls_box = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(8)
        .halign(Align::Fill)
        .valign(Align::End)
        .margin_start(16)
        .margin_end(16)
        .margin_bottom(16)
        .css_classes(["control-dock"])
        .build();
    controls_box.append(&seek_scale);
    controls_box.append(&btn_row);

    let overlay = Overlay::new();
    overlay.set_child(Some(&gl_area));
    overlay.add_overlay(&empty_overlay);
    overlay.add_overlay(&controls_box);
    overlay.add_overlay(&osd_label);
    overlay.add_overlay(&exit_pip_btn);

    let window = ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .icon_name(APP_ID)
        .default_width(DEFAULT_WIDTH)
        .default_height(DEFAULT_HEIGHT)
        .css_classes(["susi-window"])
        .titlebar(&header)
        .child(&overlay)
        .build();

    let ui = PlayerUi {
        window: window.clone(),
        header: header.clone(),
        controls_box: controls_box.clone(),
        empty_overlay: empty_overlay.clone(),
        gl_area: gl_area.clone(),
        play_btn: play_btn.clone(),
        loop_btn: loop_btn.clone(),
        mute_btn: mute_btn.clone(),
        pip_btn: pip_btn.clone(),
        exit_pip_btn: exit_pip_btn.clone(),
        audio_menu_btn: audio_menu_btn.clone(),
        sub_menu_btn: sub_menu_btn.clone(),
        speed_menu_btn: speed_menu_btn.clone(),
        vol_scale: vol_scale.clone(),
        seek_scale: seek_scale.clone(),
        time_label: time_label.clone(),
        osd_label: osd_label.clone(),
    };

    // GLArea lifecycle for libmpv OpenGL rendering; flush queued initial files once ready
    {
        let st_realize = state.clone();
        let ui_realize = ui.clone();
        gl_area.connect_realize(move |area| {
            area.make_current();
            if area.error().is_some() {
                st_realize.borrow_mut().render_failed = true;
                show_osd(&ui_realize.osd_label, &st_realize, "OpenGL init failed");
            } else {
                let area_weak = glib::SendWeakRef::from(area.downgrade());
                let mpv = st_realize.borrow().mpv.clone();
                let init_res = mpv.map(|mpv| {
                    mpv.init_render_context(move || {
                        let weak = area_weak.clone();
                        glib::MainContext::default().invoke(move || {
                            if let Some(a) = weak.upgrade() {
                                a.queue_render();
                            }
                        });
                    })
                });
                if let Some(Err(err)) = init_res {
                    st_realize.borrow_mut().render_failed = true;
                    show_osd(
                        &ui_realize.osd_label,
                        &st_realize,
                        &format!("Video render error: {err}"),
                    );
                }
                area.queue_render();
            }

            let pending = std::mem::take(&mut st_realize.borrow_mut().pending_files);
            if !pending.is_empty() {
                open_files(&pending, &ui_realize, &st_realize);
            }
        });
    }
    {
        let st_render = state.clone();
        gl_area.connect_render(move |area, _ctx| {
            let scale = area.scale_factor().max(1);
            let w = area.width() * scale;
            let h = area.height() * scale;
            let mpv = st_render.borrow().mpv.clone();
            if let Some(mpv) = mpv {
                mpv.render(w, h);
            }
            Propagation::Stop
        });
    }
    {
        let st_unrealize = state.clone();
        gl_area.connect_unrealize(move |area| {
            area.make_current();
            let mpv = st_unrealize.borrow().mpv.clone();
            if let Some(mpv) = mpv {
                mpv.destroy_render_context();
            }
        });
    }

    // Keep headerbar synced cleanly across fullscreen transitions without resizing during HUD auto-hide
    {
        let ui_fs = ui.clone();
        let st_fs = state.clone();
        window.connect_fullscreened_notify(move |win| {
            let is_fs = win.is_fullscreen();
            let is_pip = st_fs.borrow().is_pip;
            ui_fs.header.set_visible(!is_fs && !is_pip);
            reveal_hud(&ui_fs, &st_fs);
        });
    }

    // Capture-phase mouse movement across the whole overlay (video + controls) to show/hide HUD
    {
        let motion = EventControllerMotion::new();
        motion.set_propagation_phase(PropagationPhase::Capture);
        let ui_m = ui.clone();
        let st_m = state.clone();
        motion.connect_motion(move |_, x, y| {
            let moved = {
                let mut st = st_m.borrow_mut();
                let prev = st.last_pointer_pos;
                st.last_pointer_pos = Some((x, y));
                should_reveal_on_motion(prev, (x, y))
            };
            if moved {
                reveal_hud(&ui_m, &st_m);
            }
        });
        let ui_e = ui.clone();
        let st_e = state.clone();
        motion.connect_enter(move |_, x, y| {
            let should_reveal = {
                let mut st = st_e.borrow_mut();
                st.last_pointer_pos = Some((x, y));
                // Ignore synthetic crossing events fired right when hiding controls/cursor.
                st.last_hud_hide
                    .is_none_or(|t| t.elapsed() > Duration::from_millis(250))
            };
            if should_reveal {
                reveal_hud(&ui_e, &st_e);
            }
        });
        let st_l = state.clone();
        motion.connect_leave(move |_| {
            st_l.borrow_mut().last_pointer_pos = None;
        });
        overlay.add_controller(motion);
    }

    // Single-click play/pause (debounced on release) + double-click left/right seek & center fullscreen
    {
        let click = GestureClick::builder().button(1).build();
        let ui_press = ui.clone();
        let st_press = state.clone();
        click.connect_pressed(move |_, n_press, x, _| {
            reveal_hud(&ui_press, &st_press);
            if !st_press.borrow().has_video {
                return;
            }
            if n_press == 2 {
                cancel_pending_click(&st_press);
                let width = ui_press.gl_area.width() as f64;
                match classify_click_zone(x, width) {
                    ClickZone::Left => seek_relative(&ui_press, &st_press, -SEEK_STEP_SECS, true),
                    ClickZone::Right => seek_relative(&ui_press, &st_press, SEEK_STEP_SECS, true),
                    ClickZone::Center => toggle_fullscreen(&ui_press, &st_press),
                }
            }
        });

        let ui_rel = ui.clone();
        let st_rel = state.clone();
        click.connect_released(move |_, n_press, _, _| {
            if n_press != 1 {
                return;
            }
            let (has_video, was_dragging) = {
                let st = st_rel.borrow();
                (st.has_video, st.pip_dragging)
            };
            if !has_video || was_dragging {
                return;
            }
            cancel_pending_click(&st_rel);
            let ui_cb = ui_rel.clone();
            let st_cb = st_rel.clone();
            let id = glib::timeout_add_local_once(
                Duration::from_millis(CLICK_DEBOUNCE_MS),
                move || {
                    let was_dragging = {
                        let mut st = st_cb.borrow_mut();
                        st.click_timeout = None;
                        st.pip_dragging
                    };
                    if !was_dragging {
                        toggle_play_pause(&ui_cb, &st_cb);
                    }
                },
            );
            st_rel.borrow_mut().click_timeout = Some(id);
        });
        gl_area.add_controller(click);
    }

    // Draggable window anywhere on video surface while in PiP mode
    {
        let drag = GestureDrag::builder().button(1).build();
        let st_begin = state.clone();
        drag.connect_drag_begin(move |_, _, _| {
            st_begin.borrow_mut().pip_dragging = false;
        });
        let ui_drag = ui.clone();
        let st_drag = state.clone();
        drag.connect_drag_update(move |gesture, offset_x, offset_y| {
            let (is_pip, already_dragging) = {
                let st = st_drag.borrow();
                (st.is_pip, st.pip_dragging)
            };
            if !is_pip || already_dragging {
                return;
            }
            if offset_x.hypot(offset_y) < PIP_DRAG_THRESHOLD_PX {
                return;
            }
            cancel_pending_click(&st_drag);
            st_drag.borrow_mut().pip_dragging = true;
            gesture.set_state(EventSequenceState::Claimed);

            if let (Some((start_x, start_y)), Some(device), Some(surface)) = (
                gesture.start_point(),
                gesture.device(),
                ui_drag.window.surface(),
            ) {
                if let Ok(toplevel) = surface.downcast::<Toplevel>() {
                    let pt = gtk4::graphene::Point::new(
                        (start_x + offset_x) as f32,
                        (start_y + offset_y) as f32,
                    );
                    let win_pt = ui_drag
                        .gl_area
                        .compute_point(&ui_drag.window, &pt)
                        .unwrap_or(pt);
                    let (tx, ty) = ui_drag.window.surface_transform();
                    toplevel.begin_move(
                        &device,
                        1,
                        win_pt.x() as f64 + tx,
                        win_pt.y() as f64 + ty,
                        gesture.current_event_time(),
                    );
                }
            }
        });
        let st_end = state.clone();
        drag.connect_drag_end(move |_, _, _| {
            st_end.borrow_mut().pip_dragging = false;
        });
        let st_cancel = state.clone();
        drag.connect_cancel(move |_, _| {
            st_cancel.borrow_mut().pip_dragging = false;
        });
        gl_area.add_controller(drag);
    }

    // Dynamic popover menus for Audio, Subtitles, and Playback Speed
    {
        let ui_a = ui.clone();
        let st_a = state.clone();
        audio_menu_btn.set_create_popup_func(move |btn| {
            let popover = build_audio_popover(&ui_a, &st_a);
            btn.set_popover(Some(&popover));
        });
    }
    {
        let ui_s = ui.clone();
        let st_s = state.clone();
        sub_menu_btn.set_create_popup_func(move |btn| {
            let popover = build_subtitle_popover(&ui_s, &st_s);
            btn.set_popover(Some(&popover));
        });
    }
    {
        let ui_sp = ui.clone();
        let st_sp = state.clone();
        speed_menu_btn.set_create_popup_func(move |btn| {
            let popover = build_speed_popover(&ui_sp, &st_sp);
            btn.set_popover(Some(&popover));
        });
    }

    // Register single-window open callback for subsequent `connect_open` calls
    {
        let ui_open = ui.clone();
        let st_open = state.clone();
        *open_handler.borrow_mut() = Some(Rc::new(move |files: &[gio::File]| {
            open_files(files, &ui_open, &st_open);
        }));
    }

    // Open file dialog (header button + empty state primary CTA)
    {
        let ui_open = ui.clone();
        let st_open = state.clone();
        open_btn.connect_clicked(move |_| open_video_dialog(&ui_open, &st_open));
    }
    {
        let ui_open = ui.clone();
        let st_open = state.clone();
        empty_open_btn.connect_clicked(move |_| open_video_dialog(&ui_open, &st_open));
    }

    // Transport buttons
    {
        let ui_p = ui.clone();
        let st_p = state.clone();
        play_btn.connect_clicked(move |_| toggle_play_pause(&ui_p, &st_p));
    }
    {
        let ui_stop = ui.clone();
        let st = state.clone();
        stop_btn.connect_clicked(move |_| {
            save_current_position(&st, false);
            let (at_eof, last_dur, mpv) = {
                let mut guard = st.borrow_mut();
                guard.is_paused = true;
                (guard.at_eof, guard.last_duration, guard.mpv.clone())
            };
            let dur = if at_eof {
                last_dur
            } else if let Some(mpv) = mpv {
                mpv.set_paused(true);
                mpv.seek_absolute(0.0);
                mpv.duration()
            } else {
                0.0
            };
            update_play_icon(&ui_stop.play_btn, false);
            set_seek_value(&ui_stop.seek_scale, &st, 0.0);
            if dur > 0.0 {
                ui_stop
                    .time_label
                    .set_text(&format!("00:00 / {}", format_time((dur * 1_000_000.0) as i64)));
            } else if !at_eof {
                ui_stop.time_label.set_text("00:00 / 00:00");
            }
            reveal_hud(&ui_stop, &st);
        });
    }
    {
        let ui_b = ui.clone();
        let st = state.clone();
        back_btn.connect_clicked(move |_| seek_relative(&ui_b, &st, -SEEK_STEP_SECS, false));
    }
    {
        let ui_f = ui.clone();
        let st = state.clone();
        fwd_btn.connect_clicked(move |_| seek_relative(&ui_f, &st, SEEK_STEP_SECS, false));
    }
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
    {
        let ui_full = ui.clone();
        let st_full = state.clone();
        full_btn.connect_clicked(move |_| toggle_fullscreen(&ui_full, &st_full));
    }

    // Loop, Mute, Volume
    {
        let st = state.clone();
        loop_btn.connect_toggled(move |btn| {
            if let Some(mpv) = st.borrow().mpv.clone() {
                mpv.set_loop_file(btn.is_active());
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
            if let Some(mpv) = st.borrow().mpv.clone() {
                mpv.set_muted(muted);
            }
        });
    }
    {
        let st = state.clone();
        vol_scale.connect_value_changed(move |scale| {
            if let Some(mpv) = st.borrow().mpv.clone() {
                mpv.set_volume(scale.value());
            }
        });
    }

    // Seek bar scrub
    {
        let st = state.clone();
        let ui_seek = ui.clone();
        seek_scale.connect_value_changed(move |scale| {
            if st.borrow().updating_seek {
                return;
            }
            let (at_eof, last_dur) = {
                let guard = st.borrow();
                (guard.at_eof, guard.last_duration)
            };
            if at_eof {
                if last_dur > 0.0 {
                    let target = (scale.value() / 1000.0) * last_dur;
                    reload_current_video(&ui_seek, &st, Some(target));
                }
                return;
            }
            if let Some(mpv) = st.borrow().mpv.clone() {
                let dur = mpv.duration();
                if dur > 0.0 {
                    let target = (scale.value() / 1000.0) * dur;
                    mpv.seek_absolute(target);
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

    // Drag-and-drop (supports videos and external subtitle files)
    {
        let drop_target = DropTarget::new(FileList::static_type(), DragAction::COPY);
        let ui_drop = ui.clone();
        let st_drop = state.clone();
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(file_list) = value.get::<FileList>() {
                let files = file_list.files();
                if files.is_empty() {
                    return false;
                }
                if files.len() == 1 {
                    if let Some(path) = files[0].path() {
                        if utils::is_subtitle_file(&path) && st_drop.borrow().has_video {
                            let path_str = path.to_string_lossy().into_owned();
                            let mpv = st_drop.borrow().mpv.clone();
                            let res = mpv
                                .as_ref()
                                .map(|m| m.add_subtitle(&path_str, true))
                                .unwrap_or_else(|| Err("Playback engine unavailable".into()));
                            match res {
                                Ok(()) => {
                                    let name = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| "subtitle".into());
                                    show_osd(
                                        &ui_drop.osd_label,
                                        &st_drop,
                                        &format!("Loaded subtitle: {name}"),
                                    );
                                }
                                Err(err) => {
                                    show_osd(
                                        &ui_drop.osd_label,
                                        &st_drop,
                                        &format!("Subtitle error: {err}"),
                                    );
                                }
                            }
                            return true;
                        }
                    }
                }
                open_files(&files, &ui_drop, &st_drop);
                return true;
            }
            false
        });
        window.add_controller(drop_target);
    }

    // Capture-phase keyboard shortcuts (passes navigation through when a popover menu is open)
    {
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);

        let ui_key = ui.clone();
        let st_key = state.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if is_any_popover_open(&ui_key) && !matches!(key, Key::Escape) {
                return Propagation::Proceed;
            }
            match key {
                Key::space => {
                    toggle_play_pause(&ui_key, &st_key);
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
                Key::a | Key::A => {
                    cycle_audio_track(&ui_key, &st_key);
                    Propagation::Stop
                }
                Key::v | Key::V => {
                    cycle_subtitle_track(&ui_key, &st_key);
                    Propagation::Stop
                }
                Key::bracketleft => {
                    let next = step_speed(st_key.borrow().current_speed, -1);
                    set_speed(&ui_key, &st_key, next);
                    Propagation::Stop
                }
                Key::bracketright => {
                    let next = step_speed(st_key.borrow().current_speed, 1);
                    set_speed(&ui_key, &st_key, next);
                    Propagation::Stop
                }
                Key::BackSpace => {
                    set_speed(&ui_key, &st_key, 1.0);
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
                    if is_any_popover_open(&ui_key) {
                        popdown_all_menus(&ui_key);
                        Propagation::Stop
                    } else if st_key.borrow().is_pip {
                        toggle_pip(&ui_key, &st_key, false);
                        Propagation::Stop
                    } else if ui_key.window.is_fullscreen() {
                        toggle_fullscreen(&ui_key, &st_key);
                        Propagation::Stop
                    } else {
                        Propagation::Proceed
                    }
                }
                Key::Right => {
                    seek_relative(&ui_key, &st_key, SEEK_STEP_SECS, true);
                    Propagation::Stop
                }
                Key::Left => {
                    seek_relative(&ui_key, &st_key, -SEEK_STEP_SECS, true);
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
            }
        });
        window.add_controller(key_ctrl);
    }

    // Periodic event pump, timeline sync, periodic resume save, and HUD auto-hide
    {
        let st_weak = Rc::downgrade(&state);
        let ui_weak = ui.clone();
        let win_weak = window.downgrade();
        let source_id = glib::timeout_add_local(Duration::from_millis(100), move || {
            let (Some(_win), Some(st)) = (win_weak.upgrade(), st_weak.upgrade()) else {
                return glib::ControlFlow::Break;
            };

            handle_mpv_events(&ui_weak, &st);

            let (has_video, is_paused, should_save, should_hide_hud) = {
                let (active_video, paused, mpv) = {
                    let guard = st.borrow();
                    (guard.has_video && !guard.at_eof, guard.is_paused, guard.mpv.clone())
                };
                if active_video {
                    let (pos, dur) = match mpv {
                        Some(mpv) => (mpv.position(), mpv.duration()),
                        None => (0.0, 0.0),
                    };

                    let is_scrubbing = ui_weak
                        .seek_scale
                        .state_flags()
                        .contains(gtk4::StateFlags::ACTIVE);
                    if dur > 0.0 {
                        if !is_scrubbing {
                            set_seek_value(&ui_weak.seek_scale, &st, (pos / dur) * 1000.0);
                        }
                        ui_weak.time_label.set_text(&format!(
                            "{} / {}",
                            format_time((pos * 1_000_000.0) as i64),
                            format_time((dur * 1_000_000.0) as i64)
                        ));
                    } else {
                        if !is_scrubbing {
                            set_seek_value(&ui_weak.seek_scale, &st, 0.0);
                        }
                        let dur_str = if pos > 0.0 { "--:--" } else { "00:00" };
                        ui_weak.time_label.set_text(&format!(
                            "{} / {}",
                            format_time((pos * 1_000_000.0) as i64),
                            dur_str
                        ));
                    }

                    let guard = st.borrow();
                    let slider_active = ui_weak
                        .seek_scale
                        .state_flags()
                        .contains(gtk4::StateFlags::ACTIVE)
                        || ui_weak
                            .vol_scale
                            .state_flags()
                            .contains(gtk4::StateFlags::ACTIVE);
                    let save_due = guard.current_path.is_some()
                        && guard.file_loaded
                        && !guard.is_paused
                        && guard.last_position_save.elapsed()
                            >= Duration::from_secs(POSITION_SAVE_INTERVAL_SECS);
                    let hide_due = guard.has_video
                        && !guard.is_paused
                        && !slider_active
                        && !is_any_popover_open(&ui_weak)
                        && guard.last_motion.elapsed().as_secs_f64() >= HUD_HIDE_DELAY_SECS;
                    (guard.has_video, guard.is_paused, save_due, hide_due)
                } else {
                    (active_video, paused, false, false)
                }
            };

            if should_save {
                save_current_position(&st, false);
            }
            if has_video && !is_paused && should_hide_hud {
                set_hud_visible(&ui_weak, &st, false);
            }

            glib::ControlFlow::Continue
        });
        state.borrow_mut().sync_timeout = Some(source_id);
    }

    // Save position and clean up timers, mpv, and open callback on window close
    {
        let st_close = state.clone();
        let open_ref = open_handler.clone();
        let gl_close = gl_area.clone();
        window.connect_close_request(move |_| {
            *open_ref.borrow_mut() = None;
            save_current_position(&st_close, false);
            {
                let mut st = st_close.borrow_mut();
                if let Some(id) = st.osd_timeout.take() {
                    id.remove();
                }
                if let Some(id) = st.click_timeout.take() {
                    id.remove();
                }
                if let Some(id) = st.sync_timeout.take() {
                    id.remove();
                }
            }
            if gl_close.is_realized() {
                gl_close.make_current();
            }
            let mpv = st_close.borrow_mut().mpv.take();
            if let Some(mpv) = mpv {
                mpv.destroy_render_context();
            }
            Propagation::Proceed
        });
    }

    if !initial_files.is_empty() {
        open_files(initial_files, &ui, &state);
    }

    window.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_logo_decodes_to_256px_texture() {
        let texture = load_embedded_logo_texture().expect("embedded PNG logo should decode");
        assert_eq!((texture.width(), texture.height()), (256, 256));
    }
}
