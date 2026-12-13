//! Custom Start Page background (image or looping video) + Liquid Glass UI styling.
//!
//! Renders full-bleed cover-cropped media behind the Start Page (`Order::Background`),
//! paired with translucent frosted glass panel/card helpers and an in-app
//! Background & Liquid Glass modal accessible right from the Start Page header
//! or Studio Settings.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::Duration;

use egui::{
    Align, Align2, Color32, ColorImage, CornerRadius, FontId, Frame, LayerId, Layout, Margin, Pos2,
    Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use rustudio_core::rustudio_settings as rs;
use rustudio_engine::{theme, ti};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
}

impl MediaKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "heic" | "heif" => {
                Some(MediaKind::Image)
            }
            "mp4" | "mov" | "webm" | "mkv" | "m4v" | "3gp" | "avi" => Some(MediaKind::Video),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MediaKind::Image => "Image",
            MediaKind::Video => "Looping Video",
        }
    }
}

pub const PICKER_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "bmp", "gif", "heic", "heif", "mp4", "mov", "webm", "mkv", "m4v",
];

enum LoadResult {
    Image(PathBuf, Result<(u32, u32, Vec<u8>), String>),
}

struct BgState {
    loaded_path: Option<PathBuf>,
    kind: Option<MediaKind>,
    loading: bool,
    error: Option<String>,
    tex: Option<TextureHandle>,
    video_seq: u32,
    video_started: bool,
    video_paused: bool,
    rx: Option<Receiver<LoadResult>>,
}

impl Default for BgState {
    fn default() -> Self {
        Self {
            loaded_path: None,
            kind: None,
            loading: false,
            error: None,
            tex: None,
            video_seq: 0,
            video_started: false,
            video_paused: false,
            rx: None,
        }
    }
}

static STATE: Mutex<Option<BgState>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut BgState) -> R) -> R {
    let mut guard = STATE.lock().unwrap();
    let st = guard.get_or_insert_with(BgState::default);
    f(st)
}

/// True when a valid custom background path is currently configured.
pub fn is_active() -> bool {
    rs::custom_bg_path().is_some()
}

/// True when a custom background is active AND Liquid Glass UI is enabled.
pub fn is_glass() -> bool {
    is_active() && rs::custom_bg_glass()
}

/// True when the custom background should also show behind the Editor UI.
pub fn is_editor_bg_active() -> bool {
    is_active() && rs::custom_bg_in_editor()
}

/// True when Liquid Glass surfaces should be used inside the Editor UI.
pub fn is_editor_glass() -> bool {
    is_editor_bg_active() && rs::custom_bg_glass()
}

/// Returns an `egui_dock::Style` adapted with Liquid Glass translucent panels
/// and crisp rim borders when editor background + Liquid Glass are active.
pub fn dock_style(style: &egui::Style) -> egui_dock::Style {
    let mut s = theme::dock_style(style);
    if is_editor_glass() {
        let rim = if theme::is_dark() {
            Color32::from_white_alpha(44)
        } else {
            Color32::from_black_alpha(36)
        };
        s.tab_bar.bg_fill = glass_fill(theme::panel_dark(), 0.04);
        s.tab_bar.hline_color = rim;
        s.tab.active.bg_fill = glass_fill(theme::active_tab(), 0.14);
        s.tab.active.outline_color = rim;
        s.tab.focused.bg_fill = glass_fill(theme::active_tab(), 0.14);
        s.tab.focused.outline_color = rim;
        s.tab.hovered.bg_fill = glass_fill(theme::hover_bg(), 0.12);
        s.tab.active_with_kb_focus = s.tab.active.clone();
        s.tab.focused_with_kb_focus = s.tab.focused.clone();
        s.tab.tab_body.bg_fill = glass_fill(theme::panel(), 0.04);
        s.separator.color_idle = rim;
    }
    s
}

/// Computes `object-fit: cover` UV coordinates for a texture of `tex_size`
/// rendered inside `rect`.
pub fn cover_uv(tex_size: Vec2, rect: Rect) -> Rect {
    let tw = tex_size.x.max(1.0);
    let th = tex_size.y.max(1.0);
    let rw = rect.width().max(1.0);
    let rh = rect.height().max(1.0);
    let tex_aspect = tw / th;
    let rect_aspect = rw / rh;
    if rect_aspect > tex_aspect {
        let v_span = (tex_aspect / rect_aspect).clamp(0.05, 1.0);
        let v_top = (1.0 - v_span) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, v_top), Pos2::new(1.0, (v_top + v_span).min(1.0)))
    } else {
        let u_span = (rect_aspect / tex_aspect).clamp(0.05, 1.0);
        let u_left = (1.0 - u_span) * 0.5;
        Rect::from_min_max(Pos2::new(u_left, 0.0), Pos2::new((u_left + u_span).min(1.0), 1.0))
    }
}

/// Converts an opaque theme surface color into a Liquid Glass translucent fill
/// scaled by `custom_bg_glass_opacity` and `boost` (e.g. `+0.08` for inputs/modals).
pub fn glass_fill(base: Color32, boost: f32) -> Color32 {
    if !is_glass() {
        return base;
    }
    let pct = (rs::custom_bg_glass_opacity_pct() as f32 / 100.0 + boost).clamp(0.12, 0.94);
    let alpha = (pct * 255.0).round() as u8;
    let [r, g, b, _] = base.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// Returns the Liquid Glass stroke for panels, cards, inputs, and buttons.
pub fn glass_stroke(active: bool) -> Stroke {
    if active {
        return Stroke::new(1.5, theme::select());
    }
    if is_glass() {
        let rim = if theme::is_dark() {
            Color32::from_white_alpha(46)
        } else {
            Color32::from_black_alpha(38)
        };
        return Stroke::new(1.0, rim);
    }
    Stroke::new(
        1.0,
        theme::divider().gamma_multiply(if theme::is_dark() { 0.72 } else { 0.85 }),
    )
}

/// Paints a subtle top-edge Liquid Glass specular highlight inside `rect`.
pub fn paint_glass_sheen(p: &egui::Painter, rect: Rect, cr: CornerRadius) {
    if !is_glass() || rect.height() < 12.0 || rect.width() < 24.0 {
        return;
    }
    let band_h = (rect.height() * 0.28).clamp(4.0, 26.0);
    let top_band = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + band_h));
    let sheen_cr = CornerRadius {
        nw: cr.nw,
        ne: cr.ne,
        sw: 0,
        se: 0,
    };
    let sheen = if theme::is_dark() {
        Color32::from_white_alpha(12)
    } else {
        Color32::from_white_alpha(36)
    };
    p.rect_filled(top_band, sheen_cr, sheen);
}

fn backgrounds_dir() -> PathBuf {
    rustudio_core::paths::config().join("rustudio").join("backgrounds")
}

/// Copies a user-picked image or video into Rustudio's persistent backgrounds
/// directory (`active_bg.<ext>`), replaces any previous copy, and activates it.
pub fn import_picked_file(src: &Path) -> Result<PathBuf, String> {
    let kind = MediaKind::from_path(src).ok_or_else(|| {
        "Unsupported file type. Choose an image (PNG, JPG, WebP, GIF) or video (MP4, MOV, WebM)."
            .to_string()
    })?;

    #[cfg(not(target_os = "android"))]
    if kind == MediaKind::Video {
        return Err("Looping video backgrounds are supported on Android; please pick a PNG or JPEG image on desktop.".into());
    }

    let dir = backgrounds_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to prepare background folder: {e}"))?;

    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| if kind == MediaKind::Video { "mp4".into() } else { "png".into() });
    let dst = dir.join(format!("active_bg.{ext}"));

    // Clean up older active_bg.* files with a different extension.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p != dst
                && p.file_stem()
                    .is_some_and(|s| s.to_string_lossy() == "active_bg")
            {
                let _ = std::fs::remove_file(&p);
            }
        }
    }

    if src != dst {
        std::fs::copy(src, &dst).map_err(|e| format!("Failed to copy background file: {e}"))?;
        // On Android, SAF picks copy into `<files_dir>/imports/`; remove that duplicate copy.
        #[cfg(target_os = "android")]
        if src
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == "imports")
        {
            let _ = std::fs::remove_file(src);
        }
    }

    let dst_str = dst.to_string_lossy().into_owned();
    rs::set_custom_bg_path(Some(&dst_str));
    rs::flush();
    invalidate_loaded();
    Ok(dst)
}

/// Removes the active custom background and resets the setting.
pub fn clear_background() {
    #[cfg(target_os = "android")]
    rustudio_core::android_ffi::stop_background_video();

    let dir = backgrounds_dir();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.file_stem()
                .is_some_and(|s| s.to_string_lossy() == "active_bg")
            {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    rs::set_custom_bg_path(None);
    rs::flush();
    invalidate_loaded();
}

pub fn invalidate_loaded() {
    with_state(|st| {
        st.loaded_path = None;
        st.kind = None;
        st.loading = false;
        st.error = None;
        st.tex = None;
        st.video_seq = 0;
        st.video_started = false;
        st.video_paused = false;
        st.rx = None;
    });
}

/// Pauses any active background video decoder when leaving the Start Page.
pub fn pause_when_hidden() {
    with_state(|st| {
        if st.video_started && !st.video_paused {
            st.video_paused = true;
            #[cfg(target_os = "android")]
            rustudio_core::android_ffi::set_background_video_paused(true);
        }
    });
}

fn decode_image_file(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read image: {e}"))?;
    if let Ok(img) = image::load_from_memory(&bytes) {
        let mut rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        const MAX_DIM: u32 = 1920;
        if w > MAX_DIM || h > MAX_DIM {
            let scale = MAX_DIM as f32 / (w.max(h) as f32);
            let nw = ((w as f32 * scale).round() as u32).max(1);
            let nh = ((h as f32 * scale).round() as u32).max(1);
            rgba = image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::Triangle);
        }
        let (fw, fh) = rgba.dimensions();
        return Ok((fw, fh, rgba.into_raw()));
    }

    #[cfg(target_os = "android")]
    if let Some((w, h, rgba)) = rustudio_core::android_ffi::decode_image_rgba(path, 1920) {
        return Ok((w, h, rgba));
    }

    Err("Could not decode image file (supported: PNG, JPEG, WebP, GIF).".into())
}

fn sync_media_and_poll(ctx: &egui::Context) -> (Option<TextureHandle>, Option<MediaKind>, bool, Option<String>) {
    let configured = rs::custom_bg_path();
    with_state(|st| {
        if configured != st.loaded_path {
            if st.video_started {
                #[cfg(target_os = "android")]
                rustudio_core::android_ffi::stop_background_video();
                st.video_started = false;
            }
            st.loaded_path = configured.clone();
            st.tex = None;
            st.error = None;
            st.loading = false;
            st.video_seq = 0;
            st.video_paused = false;
            st.rx = None;

            if let Some(ref p) = configured {
                if !p.exists() {
                    st.kind = MediaKind::from_path(p);
                    st.error = Some("Background file not found.".into());
                } else if let Some(kind) = MediaKind::from_path(p) {
                    st.kind = Some(kind);
                    match kind {
                        MediaKind::Image => {
                            let (tx, rx) = channel();
                            st.rx = Some(rx);
                            st.loading = true;
                            let path_clone = p.clone();
                            let ctx_clone = ctx.clone();
                            std::thread::Builder::new()
                                .name("bg-image-decode".into())
                                .spawn(move || {
                                    let res = decode_image_file(&path_clone);
                                    let _ = tx.send(LoadResult::Image(path_clone, res));
                                    ctx_clone.request_repaint();
                                })
                                .ok();
                        }
                        MediaKind::Video => {
                            #[cfg(target_os = "android")]
                            {
                                rustudio_core::android_ffi::start_background_video(p);
                                st.video_started = true;
                                st.loading = true;
                            }
                            #[cfg(not(target_os = "android"))]
                            {
                                st.error = Some(
                                    "Video backgrounds play on Android; choose a PNG or JPEG image on desktop."
                                        .into(),
                                );
                            }
                        }
                    }
                } else {
                    st.kind = None;
                    st.error = Some("Unsupported background file format.".into());
                }
            } else {
                st.kind = None;
            }
        }

        // Poll async image decode result.
        if let Some(rx) = &st.rx {
            if let Ok(LoadResult::Image(path, res)) = rx.try_recv() {
                if st.loaded_path.as_ref() == Some(&path) {
                    st.loading = false;
                    match res {
                        Ok((w, h, rgba)) => {
                            let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                            st.tex = Some(ctx.load_texture(
                                "rustudio_start_bg_image",
                                ci,
                                TextureOptions::LINEAR,
                            ));
                            st.error = None;
                        }
                        Err(e) => {
                            st.error = Some(e);
                        }
                    }
                }
                st.rx = None;
            }
        }

        // Poll Android hardware video frame if active.
        #[cfg(target_os = "android")]
        if st.kind == Some(MediaKind::Video) && st.video_started {
            if st.video_paused {
                st.video_paused = false;
                rustudio_core::android_ffi::set_background_video_paused(false);
            }
            if let Some((seq, w, h, rgba)) =
                rustudio_core::android_ffi::poll_background_video_frame(st.video_seq)
            {
                st.video_seq = seq;
                st.loading = false;
                st.error = None;
                let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                match &mut st.tex {
                    Some(tex) => tex.set(ci, TextureOptions::LINEAR),
                    None => {
                        st.tex = Some(ctx.load_texture(
                            "rustudio_start_bg_video",
                            ci,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
            } else if let Some(err) = rustudio_core::android_ffi::background_video_error() {
                st.loading = false;
                st.error = Some(format!("Video playback error: {err}"));
            }
            if st.error.is_none() {
                ctx.request_repaint_after(Duration::from_millis(33));
            }
        }

        (st.tex.clone(), st.kind, st.loading, st.error.clone())
    })
}

/// Paints the Start Page background image or video on `Order::Background`,
/// followed by the configurable dim veil.
pub fn paint_start_background(ctx: &egui::Context) {
    let Some(_) = rs::custom_bg_path() else {
        pause_when_hidden();
        return;
    };

    let (tex, _, _, _) = sync_media_and_poll(ctx);
    let rect = ctx.content_rect();
    let p = ctx.layer_painter(LayerId::background());
    p.rect_filled(rect, CornerRadius::ZERO, theme::bg());
    if let Some(tex) = tex {
        let uv = cover_uv(tex.size_vec2(), rect);
        p.add(
            egui::epaint::RectShape::filled(rect, CornerRadius::ZERO, Color32::WHITE)
                .with_texture(tex.id(), uv),
        );
    }
    let dim_pct = rs::custom_bg_dim_pct();
    if dim_pct > 0 {
        let a = ((dim_pct as f32 / 100.0) * 255.0).round() as u8;
        let veil = if theme::is_dark() {
            Color32::from_black_alpha(a)
        } else {
            Color32::from_white_alpha(a)
        };
        p.rect_filled(rect, CornerRadius::ZERO, veil);
    }
}

/// Action returned by [`show_modal`].
pub enum ModalAction {
    None,
    PickMedia,
    Clear,
}

/// Renders the Start Page Background & Liquid Glass customization modal.
pub fn show_modal(ctx: &egui::Context, open: &mut bool) -> ModalAction {
    let mut action = ModalAction::None;
    if !*open {
        return action;
    }

    let (tex, kind, loading, error) = sync_media_and_poll(ctx);
    let current_path = rs::custom_bg_path();
    let mut glass_on = rs::custom_bg_glass();
    let mut editor_on = rs::custom_bg_in_editor();
    let mut glass_pct = rs::custom_bg_glass_opacity_pct();
    let mut dim_pct = rs::custom_bg_dim_pct();

    let modal_w = (ctx.content_rect().width() - 36.0).clamp(280.0, 440.0);
    let card_fill = glass_fill(
        if theme::is_dark() { theme::panel_dark() } else { theme::panel() },
        0.16,
    );
    let modal = egui::Modal::new(egui::Id::new("start_custom_bg_modal"))
        .frame(
            Frame::new()
                .fill(card_fill)
                .stroke(glass_stroke(false))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(18.0),
        )
        .show(ctx, |ui| {
            ui.set_width(modal_w);
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                ti::paint(ui.painter(), ir, "photo", theme::accent());
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Background & Liquid Glass")
                        .size(16.0)
                        .strong()
                        .color(theme::text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (xr, xresp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                    ui.painter().circle_filled(
                        xr.center(),
                        14.0,
                        if xresp.hovered() {
                            theme::active_tab()
                        } else {
                            theme::panel_alt()
                        },
                    );
                    ti::paint(
                        ui.painter(),
                        Rect::from_center_size(xr.center(), Vec2::splat(14.0)),
                        "x",
                        theme::text(),
                    );
                    if xresp.clicked() {
                        *open = false;
                    }
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new("Set a custom photo or looping video behind the Start Page and Editor UI with translucent Liquid Glass panels.")
                    .size(12.5)
                    .color(theme::text_dim()),
            );
            ui.add_space(12.0);

            // Preview card
            let preview_h = 112.0;
            let (pr, _) = ui.allocate_exact_size(Vec2::new(modal_w, preview_h), Sense::hover());
            let p = ui.painter();
            let pcr = CornerRadius::same(10);
            p.rect_filled(pr, pcr, theme::bg());
            if let Some(ref tex) = tex {
                let uv = cover_uv(tex.size_vec2(), pr);
                p.add(
                    egui::epaint::RectShape::filled(pr, pcr, Color32::WHITE)
                        .with_texture(tex.id(), uv),
                );
                let a = ((dim_pct as f32 / 100.0) * 255.0).round() as u8;
                let veil = if theme::is_dark() {
                    Color32::from_black_alpha(a)
                } else {
                    Color32::from_white_alpha(a)
                };
                p.rect_filled(pr, pcr, veil);
                // Mini Liquid Glass preview pill inside preview
                let sample = Rect::from_center_size(pr.center(), Vec2::new(modal_w * 0.62, 42.0));
                let sfill = if glass_on {
                    let alpha = ((glass_pct as f32 / 100.0) * 255.0).round() as u8;
                    let [r, g, b, _] = theme::panel_dark().to_array();
                    Color32::from_rgba_unmultiplied(r, g, b, alpha)
                } else {
                    theme::panel_dark()
                };
                p.rect_filled(sample, CornerRadius::same(9), sfill);
                p.rect_stroke(
                    sample,
                    CornerRadius::same(9),
                    Stroke::new(1.0, Color32::from_white_alpha(if glass_on { 55 } else { 30 })),
                    StrokeKind::Inside,
                );
                p.text(
                    sample.center(),
                    Align2::CENTER_CENTER,
                    if glass_on { "Liquid Glass Preview" } else { "Solid UI Preview" },
                    FontId::proportional(12.5),
                    theme::text(),
                );
            } else {
                let msg = if loading {
                    "Loading background…"
                } else if current_path.is_some() {
                    "Background preview unavailable"
                } else {
                    "No background image or video selected"
                };
                p.text(
                    pr.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(13.0),
                    theme::text_dim(),
                );
            }
            p.rect_stroke(pr, pcr, glass_stroke(false), StrokeKind::Inside);

            if let Some(ref p_buf) = current_path {
                ui.add_space(6.0);
                let fname = p_buf
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p_buf.display().to_string());
                let kind_str = kind.map_or("File", |k| k.label());
                ui.label(
                    RichText::new(format!("{kind_str}: {fname}"))
                        .size(12.0)
                        .color(theme::text_dim()),
                );
            }

            if let Some(err) = error {
                ui.add_space(6.0);
                ui.label(RichText::new(err).size(12.0).color(theme::warn()));
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let has_bg = current_path.is_some();
                let pick_w = if has_bg { (modal_w - 98.0).max(140.0) } else { modal_w };
                let pick_btn = egui::Button::new(
                    RichText::new("Choose Image or Video…")
                        .size(13.5)
                        .color(theme::text_on(theme::accent())),
                )
                .fill(theme::accent())
                .corner_radius(CornerRadius::same(9))
                .min_size(Vec2::new(pick_w, 38.0));
                if ui.add(pick_btn).clicked() {
                    action = ModalAction::PickMedia;
                }
                if has_bg {
                    let clear_btn = egui::Button::new(
                        RichText::new("Clear")
                            .size(13.5)
                            .color(theme::text()),
                    )
                    .fill(theme::panel_alt())
                    .stroke(glass_stroke(false))
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(90.0, 38.0));
                    if ui.add(clear_btn).clicked() {
                        action = ModalAction::Clear;
                    }
                }
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            if ui
                .checkbox(
                    &mut glass_on,
                    RichText::new("Liquid Glass translucent panels & cards")
                        .size(13.5)
                        .color(theme::text()),
                )
                .changed()
            {
                rs::set_custom_bg_glass(glass_on);
            }

            if ui
                .checkbox(
                    &mut editor_on,
                    RichText::new("Show background in Desktop & Mobile Editor")
                        .size(13.5)
                        .color(theme::text()),
                )
                .changed()
            {
                rs::set_custom_bg_in_editor(editor_on);
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if !glass_on {
                    ui.disable();
                }
                ui.label(
                    RichText::new("Glass opacity")
                        .size(13.0)
                        .color(theme::text_dim()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let slider = egui::Slider::new(
                        &mut glass_pct,
                        rs::CUSTOM_BG_GLASS_OPACITY_MIN..=rs::CUSTOM_BG_GLASS_OPACITY_MAX,
                    )
                    .suffix("%")
                    .clamping(egui::SliderClamping::Always);
                    if ui.add(slider).changed() {
                        rs::set_custom_bg_glass_opacity_pct(glass_pct);
                    }
                });
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Background dim")
                        .size(13.0)
                        .color(theme::text_dim()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let slider = egui::Slider::new(
                        &mut dim_pct,
                        rs::CUSTOM_BG_DIM_MIN..=rs::CUSTOM_BG_DIM_MAX,
                    )
                    .suffix("%")
                    .clamping(egui::SliderClamping::Always);
                    if ui.add(slider).changed() {
                        rs::set_custom_bg_dim_pct(dim_pct);
                    }
                });
            });
        });

    if modal.should_close() {
        *open = false;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_kind_detects_images_and_videos() {
        assert_eq!(MediaKind::from_path(Path::new("wall.png")), Some(MediaKind::Image));
        assert_eq!(MediaKind::from_path(Path::new("photo.JPEG")), Some(MediaKind::Image));
        assert_eq!(MediaKind::from_path(Path::new("anim.webp")), Some(MediaKind::Image));
        assert_eq!(MediaKind::from_path(Path::new("loop.mp4")), Some(MediaKind::Video));
        assert_eq!(MediaKind::from_path(Path::new("clip.MOV")), Some(MediaKind::Video));
        assert_eq!(MediaKind::from_path(Path::new("bg.webm")), Some(MediaKind::Video));
        assert_eq!(MediaKind::from_path(Path::new("place.rbxl")), None);
    }

    #[test]
    fn cover_uv_crops_evenly_without_distortion() {
        let uv_wide = cover_uv(Vec2::new(1920.0, 1080.0), Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 800.0)));
        assert!(uv_wide.min.x > 0.0 && uv_wide.max.x < 1.0);
        assert_eq!(uv_wide.min.y, 0.0);
        assert_eq!(uv_wide.max.y, 1.0);

        let uv_tall = cover_uv(Vec2::new(1080.0, 1920.0), Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 400.0)));
        assert_eq!(uv_tall.min.x, 0.0);
        assert_eq!(uv_tall.max.x, 1.0);
        assert!(uv_tall.min.y > 0.0 && uv_tall.max.y < 1.0);
    }
}
