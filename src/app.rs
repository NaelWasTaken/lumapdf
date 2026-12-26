use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, Frame, Key, Layout, Margin, RichText, Rounding, Sense, Shadow,
    Stroke, TextureHandle, Vec2,
};

use crate::config::{AppConfig, SavedViewMode};
use crate::pdf_engine::PdfEngine;
use crate::theme::{
    self, Palette, ReaderTheme, RADIUS_CARD, RADIUS_CONTROL, SIDEBAR_WIDTH, TOOLBAR_HEIGHT,
};

const MAX_RECENT_FILES: usize = 5;
const MAX_CACHED_PAGES: usize = 10;
const MAX_RENDERS_PER_FRAME: usize = 1;
const PAGE_GAP: f32 = 20.0_f32;
const HORIZONTAL_PADDING: f32 = 24.0_f32;
const BASE_PAGE_WIDTH: f32 = 680.0_f32;
const MIN_ZOOM: f32 = 0.5_f32;
const MAX_ZOOM: f32 = 3.0_f32;
const ZOOM_STEP: f32 = 0.1_f32;
const ZOOM_EPSILON: f32 = 0.0005_f32;
const ZOOM_RENDER_DEBOUNCE: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ViewMode {
    #[default]
    Continuous,
    SinglePage,
}

impl ViewMode {
    const ALL: [ViewMode; 2] = [ViewMode::Continuous, ViewMode::SinglePage];

    fn label(self) -> &'static str {
        match self {
            ViewMode::Continuous => "Continuous Scroll",
            ViewMode::SinglePage => "Single Page",
        }
    }

    fn from_saved(saved: SavedViewMode) -> Self {
        match saved {
            SavedViewMode::Continuous => ViewMode::Continuous,
            SavedViewMode::SinglePage => ViewMode::SinglePage,
        }
    }

    fn to_saved(self) -> SavedViewMode {
        match self {
            ViewMode::Continuous => SavedViewMode::Continuous,
            ViewMode::SinglePage => SavedViewMode::SinglePage,
        }
    }
}

#[derive(Debug, Clone)]
struct RecentEntry {
    path: PathBuf,
    display_name: String,
    page_count_label: String,
}

struct CachedPage {
    zoom_key: u32,
    texture: TextureHandle,
}

struct DocumentSession {
    path: PathBuf,
    file_name: String,
    current_page: usize,
    total_pages: usize,
    page_aspects: Vec<f32>,
    page_input: String,
    zoom: f32,
    outline: Vec<(String, usize)>,
    page_cache: HashMap<usize, CachedPage>,
    render_errors: HashMap<usize, String>,
    pending_scroll_to_page: Option<usize>,
    last_zoom_change: Option<Instant>,
}

impl DocumentSession {
    fn from_path(path: PathBuf, engine: &PdfEngine) -> Result<Self, String> {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled.pdf".to_owned());

        let is_pdf = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);

        if !is_pdf {
            return Err("Only PDF files (.pdf) are supported.".to_owned());
        }
        if !path.exists() {
            return Err(format!("File not found: {file_name}"));
        }

        let meta = engine.document_info(&path)?;

        Ok(Self {
            path,
            file_name,
            current_page: 1,
            total_pages: meta.total_pages,
            page_aspects: meta.page_aspects,
            page_input: "1".to_owned(),
            zoom: 1.0_f32,
            outline: meta.outline,
            page_cache: HashMap::new(),
            render_errors: HashMap::new(),
            pending_scroll_to_page: None,
            last_zoom_change: None,
        })
    }

    fn set_page(&mut self, page: usize, jump_scroll: bool) {
        let clamped = page.clamp(1, self.total_pages);
        self.current_page = clamped;
        self.page_input = clamped.to_string();
        if jump_scroll {
            self.pending_scroll_to_page = Some(clamped);
        }
    }

    fn set_zoom(&mut self, zoom: f32) {
        if !zoom.is_finite() {
            return;
        }
        let clamped = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if (self.zoom - clamped).abs() > ZOOM_EPSILON {
            self.zoom = clamped;
            self.last_zoom_change = Some(Instant::now());
        }
    }

    fn is_zoom_settling(&self) -> Option<Duration> {
        let changed_at = self.last_zoom_change?;
        let elapsed = changed_at.elapsed();
        if elapsed < ZOOM_RENDER_DEBOUNCE {
            Some(ZOOM_RENDER_DEBOUNCE - elapsed)
        } else {
            None
        }
    }

    fn zoom_key(&self) -> u32 {
        (self.zoom * 100.0_f32).round() as u32
    }

    fn page_aspect(&self, page_number: usize) -> f32 {
        self.page_aspects
            .get(page_number.saturating_sub(1))
            .copied()
            .unwrap_or(1.414_f32)
    }

    fn ensure_page_rendered(
        &mut self,
        ctx: &egui::Context,
        engine: &PdfEngine,
        page_number: usize,
        renders_done: &mut usize,
    ) {
        let zoom_key = self.zoom_key();
        let has_cached = if let Some(cached) = self.page_cache.get(&page_number) {
            if cached.zoom_key == zoom_key {
                return;
            }
            true
        } else {
            false
        };
        if self.render_errors.contains_key(&page_number) {
            return;
        }
        // Keep pinching silky-smooth on the GPU; re-render crisply once zoom settles.
        if has_cached {
            if let Some(remaining) = self.is_zoom_settling() {
                ctx.request_repaint_after(remaining + Duration::from_millis(16));
                return;
            }
        }
        if *renders_done >= MAX_RENDERS_PER_FRAME {
            // Keep UI responsive and render the next visible page on the next frame.
            ctx.request_repaint();
            return;
        }

        *renders_done += 1;
        let ppp = ctx.pixels_per_point();
        match engine.render_page_texture(ctx, &self.path, page_number, self.zoom, ppp) {
            Ok(texture) => {
                self.page_cache
                    .insert(page_number, CachedPage { zoom_key, texture });
                self.evict_far_pages(self.current_page);
            }
            Err(err) => {
                self.render_errors.insert(page_number, err);
            }
        }
    }

    fn evict_far_pages(&mut self, center_page: usize) {
        while self.page_cache.len() > MAX_CACHED_PAGES {
            let farthest = self
                .page_cache
                .keys()
                .copied()
                .max_by_key(|p| p.abs_diff(center_page));
            if let Some(key) = farthest {
                self.page_cache.remove(&key);
            } else {
                break;
            }
        }
    }
}

pub struct LumaPdfApp {
    config: AppConfig,
    theme: ReaderTheme,
    view_mode: ViewMode,
    pdf_engine: Option<PdfEngine>,
    document: Option<DocumentSession>,
    recent_files: Vec<RecentEntry>,
    sidebar_open: bool,
    search_open: bool,
    search_query: String,
    focus_search_next_frame: bool,
    error_message: Option<String>,
}

impl LumaPdfApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        let config = AppConfig::load();
        let theme = config.theme;
        let view_mode = ViewMode::from_saved(config.view_mode);
        let sidebar_open = config.sidebar_open;
        let recent_files = config
            .recent_paths
            .iter()
            .filter_map(|path| {
                let display_name = path.file_name()?.to_string_lossy().into_owned();
                Some(RecentEntry {
                    path: path.clone(),
                    display_name,
                    page_count_label: "PDF document".to_owned(),
                })
            })
            .collect();

        theme::apply_theme(&cc.egui_ctx, theme);

        let (pdf_engine, error_message) = match PdfEngine::load_from_exe_dir() {
            Ok(engine) => (Some(engine), None),
            Err(err) => (None, Some(err)),
        };

        let mut app = Self {
            config,
            theme,
            view_mode,
            pdf_engine,
            document: None,
            recent_files,
            sidebar_open,
            search_open: false,
            search_query: String::new(),
            focus_search_next_frame: false,
            error_message,
        };

        if let Some(path) = initial_path {
            app.open_path(path);
        }

        app
    }

    fn save_config(&mut self) {
        self.config.theme = self.theme;
        self.config.view_mode = self.view_mode.to_saved();
        self.config.sidebar_open = self.sidebar_open;
        self.config.save();
    }

    fn set_theme(&mut self, ctx: &egui::Context, theme: ReaderTheme) {
        if self.theme != theme {
            self.theme = theme;
            theme::apply_theme(ctx, theme);
            self.save_config();
        }
    }

    fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF Document", &["pdf"])
            .pick_file()
        {
            self.open_path(path);
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        let Some(engine) = self.pdf_engine.as_ref() else {
            self.error_message = Some(
                "pdfium.dll was not found next to lumapdf.exe. Keep both files in the same folder."
                    .to_owned(),
            );
            return;
        };

        match DocumentSession::from_path(path, engine) {
            Ok(doc) => {
                self.push_recent(&doc.path, &doc.file_name, doc.total_pages);
                self.config.push_recent(&doc.path);
                self.save_config();
                self.document = Some(doc);
                self.error_message = None;
                self.search_open = false;
                self.search_query.clear();
            }
            Err(err) => {
                self.error_message = Some(err);
            }
        }
    }

    fn close_document(&mut self) {
        self.document = None;
        self.search_open = false;
        self.search_query.clear();
        self.error_message = None;
    }

    fn push_recent(&mut self, path: &Path, name: &str, pages: usize) {
        self.recent_files.retain(|entry| entry.path != path);
        self.recent_files.insert(
            0,
            RecentEntry {
                path: path.to_path_buf(),
                display_name: name.to_owned(),
                page_count_label: format!("{pages} pages"),
            },
        );
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(path) = dropped.into_iter().next().and_then(|file| file.path) {
            self.open_path(path);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.wants_keyboard_input();

        let (
            open,
            toggle_sidebar,
            toggle_search,
            reset_zoom,
            zoom_in,
            zoom_out,
            zoom_delta,
            esc,
            prev,
            next,
        ) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && i.key_pressed(Key::O),
                cmd && i.key_pressed(Key::B),
                cmd && i.key_pressed(Key::F),
                cmd && i.key_pressed(Key::Num0),
                cmd && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)),
                cmd && i.key_pressed(Key::Minus),
                i.zoom_delta(),
                i.key_pressed(Key::Escape),
                !typing && (i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp)),
                !typing && (i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown)),
            )
        });

        if open {
            self.open_file_dialog();
        }
        if esc {
            if self.search_open {
                self.search_open = false;
                self.search_query.clear();
            } else {
                self.error_message = None;
            }
        }

        let mut sidebar_toggled = false;
        if let Some(doc) = self.document.as_mut() {
            if toggle_sidebar {
                sidebar_toggled = true;
            }
            if toggle_search {
                self.search_open = true;
                self.focus_search_next_frame = true;
            }
            if reset_zoom {
                doc.set_zoom(1.0_f32);
            }
            if zoom_in {
                doc.set_zoom(doc.zoom + ZOOM_STEP);
            }
            if zoom_out {
                doc.set_zoom(doc.zoom - ZOOM_STEP);
            }
            // Handles both trackpad pinch gestures and Ctrl+Scroll without double-zooming.
            if zoom_delta.is_finite()
                && zoom_delta > 0.0_f32
                && (zoom_delta - 1.0_f32).abs() > ZOOM_EPSILON
            {
                doc.set_zoom(doc.zoom * zoom_delta);
            }
            if prev && doc.current_page > 1 {
                doc.set_page(doc.current_page - 1, true);
            }
            if next && doc.current_page < doc.total_pages {
                doc.set_page(doc.current_page + 1, true);
            }
        }
        if sidebar_toggled {
            self.sidebar_open = !self.sidebar_open;
            self.save_config();
        }
    }

    fn render_toolbar(&mut self, ctx: &egui::Context, p: Palette) {
        let mut pending_open = false;
        let mut pending_close = false;
        let mut pending_toggle_sidebar = false;
        let mut pending_theme: Option<ReaderTheme> = None;
        let mut pending_view_mode: Option<ViewMode> = None;

        egui::TopBottomPanel::top("lumapdf_toolbar")
            .exact_height(TOOLBAR_HEIGHT)
            .frame(
                Frame::none()
                    .fill(p.toolbar)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(12.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(doc) = self.document.as_mut() {
                        let sidebar_btn = ui
                            .selectable_label(self.sidebar_open, "Sidebar")
                            .on_hover_text("Toggle outline (Ctrl+B)");
                        if sidebar_btn.clicked() {
                            pending_toggle_sidebar = true;
                        }

                        if ui
                            .add_enabled(doc.current_page > 1, egui::Button::new("‹"))
                            .on_hover_text("Previous page")
                            .clicked()
                        {
                            doc.set_page(doc.current_page - 1, true);
                        }
                        if ui
                            .add_enabled(
                                doc.current_page < doc.total_pages,
                                egui::Button::new("›"),
                            )
                            .on_hover_text("Next page")
                            .clicked()
                        {
                            doc.set_page(doc.current_page + 1, true);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.menu_button("•••", |ui| {
                                if ui.button("Open File...").clicked() {
                                    pending_open = true;
                                    ui.close_menu();
                                }
                                if ui.button("Close Document").clicked() {
                                    pending_close = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                ui.label(RichText::new("View").small().color(p.ink_muted));
                                for mode in ViewMode::ALL {
                                    if ui
                                        .selectable_label(self.view_mode == mode, mode.label())
                                        .clicked()
                                    {
                                        pending_view_mode = Some(mode);
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("Theme").small().color(p.ink_muted));
                                for candidate in ReaderTheme::ALL {
                                    if ui
                                        .selectable_label(
                                            self.theme == candidate,
                                            candidate.label(),
                                        )
                                        .clicked()
                                    {
                                        pending_theme = Some(candidate);
                                        ui.close_menu();
                                    }
                                }
                            });

                            if self.search_open {
                                if ui.button("×").on_hover_text("Close search (Esc)").clicked() {
                                    self.search_open = false;
                                    self.search_query.clear();
                                }
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.search_query)
                                        .hint_text("Search text...")
                                        .desired_width(160.0),
                                );
                                if self.focus_search_next_frame {
                                    resp.request_focus();
                                    self.focus_search_next_frame = false;
                                }
                            } else if ui
                                .button("Search")
                                .on_hover_text("Search document (Ctrl+F)")
                                .clicked()
                            {
                                self.search_open = true;
                                self.focus_search_next_frame = true;
                            }

                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add_space(8.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&doc.file_name)
                                            .strong()
                                            .color(p.ink_primary),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(12.0);

                                let edit = ui.add(
                                    egui::TextEdit::singleline(&mut doc.page_input)
                                        .desired_width(34.0)
                                        .horizontal_align(Align::Center),
                                );
                                if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                    if let Ok(parsed) = doc.page_input.trim().parse::<usize>() {
                                        doc.set_page(parsed, true);
                                    } else {
                                        doc.page_input = doc.current_page.to_string();
                                    }
                                }
                                ui.label(
                                    RichText::new(format!("/ {}", doc.total_pages))
                                        .color(p.ink_muted),
                                );

                                ui.add_space(12.0);
                                if ui
                                    .add_enabled(doc.zoom > MIN_ZOOM, egui::Button::new("−"))
                                    .on_hover_text("Zoom out (Ctrl+-)")
                                    .clicked()
                                {
                                    doc.set_zoom(doc.zoom - ZOOM_STEP);
                                }
                                let zoom_label = format!("{}%", (doc.zoom * 100.0_f32).round());
                                if ui
                                    .button(RichText::new(zoom_label).color(p.ink_primary))
                                    .on_hover_text("Reset zoom to 100% (Ctrl+0)")
                                    .clicked()
                                {
                                    doc.set_zoom(1.0_f32);
                                }
                                if ui
                                    .add_enabled(doc.zoom < MAX_ZOOM, egui::Button::new("+"))
                                    .on_hover_text("Zoom in (Ctrl+=)")
                                    .clicked()
                                {
                                    doc.set_zoom(doc.zoom + ZOOM_STEP);
                                }
                            });
                        });
                    } else {
                        ui.label(RichText::new("LumaPDF").strong().color(p.ink_muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.menu_button("•••", |ui| {
                                ui.label(RichText::new("View").small().color(p.ink_muted));
                                for mode in ViewMode::ALL {
                                    if ui
                                        .selectable_label(self.view_mode == mode, mode.label())
                                        .clicked()
                                    {
                                        pending_view_mode = Some(mode);
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("Theme").small().color(p.ink_muted));
                                for candidate in ReaderTheme::ALL {
                                    if ui
                                        .selectable_label(
                                            self.theme == candidate,
                                            candidate.label(),
                                        )
                                        .clicked()
                                    {
                                        pending_theme = Some(candidate);
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                    }
                });
            });

        if pending_open {
            self.open_file_dialog();
        }
        if pending_close {
            self.close_document();
        }
        if pending_toggle_sidebar {
            self.sidebar_open = !self.sidebar_open;
            self.save_config();
        }
        if let Some(theme) = pending_theme {
            self.set_theme(ctx, theme);
        }
        if let Some(mode) = pending_view_mode {
            if self.view_mode != mode {
                self.view_mode = mode;
                if let Some(doc) = self.document.as_mut() {
                    if mode == ViewMode::Continuous {
                        doc.pending_scroll_to_page = Some(doc.current_page);
                    }
                }
                self.save_config();
            }
        }
    }

    fn render_sidebar(&mut self, ctx: &egui::Context, p: Palette) {
        if !self.sidebar_open {
            return;
        }
        let Some(doc) = self.document.as_mut() else {
            return;
        };

        egui::SidePanel::left("lumapdf_sidebar")
            .exact_width(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(
                Frame::none()
                    .fill(p.sidebar)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(12.0, 14.0)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("Contents").strong().color(p.ink_primary));
                ui.add_space(10.0);

                if doc.outline.is_empty() {
                    ui.label(
                        RichText::new("No outline in this PDF.")
                            .small()
                            .color(p.ink_muted),
                    );
                    return;
                }

                let mut clicked_page: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("lumapdf_sidebar_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (title, page) in &doc.outline {
                            let selected = doc.current_page == *page;
                            let resp = ui.add_sized(
                                Vec2::new(ui.available_width(), 28.0),
                                egui::SelectableLabel::new(
                                    selected,
                                    RichText::new(title.as_str()).color(if selected {
                                        p.accent
                                    } else {
                                        p.ink_primary
                                    }),
                                ),
                            );
                            if resp.clicked() {
                                clicked_page = Some(*page);
                            }
                        }
                    });

                if let Some(page) = clicked_page {
                    doc.set_page(page, true);
                }
            });
    }

    fn render_empty_state(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut path_to_open: Option<PathBuf> = None;
        let mut pick_file = false;

        ui.vertical_centered(|ui| {
            let top_space = (ui.available_height() * 0.14).max(36.0);
            ui.add_space(top_space);

            Frame::none()
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                .rounding(Rounding::same(RADIUS_CARD))
                .inner_margin(Margin::symmetric(48.0, 44.0))
                .show(ui, |ui| {
                    ui.set_max_width(420.0);
                    ui.vertical_centered(|ui| {
                        draw_document_icon(ui, p.ink_muted);
                        ui.add_space(18.0);
                        ui.label(
                            RichText::new("Open a PDF")
                                .size(24.0)
                                .strong()
                                .color(p.ink_primary),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Drop a file here or press Ctrl+O")
                                .size(14.0)
                                .color(p.ink_muted),
                        );
                        ui.add_space(22.0);

                        let button = egui::Button::new(
                            RichText::new("Choose File")
                                .size(13.5)
                                .color(Color32::WHITE),
                        )
                        .fill(p.accent)
                        .rounding(Rounding::same(RADIUS_CONTROL))
                        .min_size(Vec2::new(128.0, 34.0));

                        if ui.add(button).clicked() {
                            pick_file = true;
                        }

                        if let Some(err) = &self.error_message {
                            ui.add_space(14.0);
                            ui.label(RichText::new(err).small().color(p.error_ink));
                        }
                    });
                });

            if !self.recent_files.is_empty() {
                ui.add_space(28.0);
                ui.allocate_ui(Vec2::new(420.0, 220.0), |ui| {
                    ui.label(RichText::new("RECENT").small().color(p.ink_muted));
                    ui.add_space(6.0);

                    for entry in &self.recent_files {
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 44.0),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                Rounding::same(RADIUS_CONTROL),
                                p.item_hover,
                            );
                        }
                        ui.painter().text(
                            rect.left_center() + Vec2::new(12.0, -7.0),
                            Align2::LEFT_CENTER,
                            &entry.display_name,
                            egui::FontId::proportional(13.5),
                            p.ink_primary,
                        );
                        ui.painter().text(
                            rect.left_center() + Vec2::new(12.0, 9.0),
                            Align2::LEFT_CENTER,
                            &entry.page_count_label,
                            egui::FontId::proportional(11.5),
                            p.ink_muted,
                        );
                        if resp.clicked() {
                            path_to_open = Some(entry.path.clone());
                        }
                    }
                });
            }
        });

        if pick_file {
            self.open_file_dialog();
        } else if let Some(path) = path_to_open {
            self.open_path(path);
        }
    }

    fn render_document_viewport(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, p: Palette) {
        let Some(engine) = self.pdf_engine.as_ref() else {
            return;
        };
        let Some(doc) = self.document.as_mut() else {
            return;
        };

        match self.view_mode {
            ViewMode::Continuous => render_continuous_viewport(ctx, ui, doc, engine, p),
            ViewMode::SinglePage => render_single_page_viewport(ctx, ui, doc, engine, p),
        }
    }
}

fn render_continuous_viewport(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    doc: &mut DocumentSession,
    engine: &PdfEngine,
    p: Palette,
) {
    let display_width = BASE_PAGE_WIDTH * doc.zoom;
    let viewport_width = ui.available_width().max(1.0_f32);
    let content_width = viewport_width.max(display_width + HORIZONTAL_PADDING * 2.0_f32);
    let page_x_offset = ((content_width - display_width) * 0.5_f32).max(HORIZONTAL_PADDING);
    let total_pages = doc.total_pages;
    let mut renders_done = 0_usize;

    // Precompute vertical offset of each page for fast visibility culling & jump-to-page.
    let mut page_tops = Vec::with_capacity(total_pages);
    let mut y = 24.0_f32;
    for page_num in 1..=total_pages {
        page_tops.push(y);
        y += display_width * doc.page_aspect(page_num) + PAGE_GAP;
    }

    let mut scroll_area = egui::ScrollArea::both()
        .id_salt("lumapdf_continuous_scroll")
        .auto_shrink([false, false]);

    if let Some(target_page) = doc.pending_scroll_to_page.take() {
        let target_idx = target_page.saturating_sub(1).min(total_pages.saturating_sub(1));
        let offset = (page_tops[target_idx] - 20.0_f32).max(0.0_f32);
        scroll_area = scroll_area.vertical_scroll_offset(offset);
    }

    let output = scroll_area.show(ui, |ui| {
        ui.set_min_width(content_width);
        let clip_top = ui.clip_rect().top();
        let clip_bottom = ui.clip_rect().bottom();
        let viewport_center_y = (clip_top + clip_bottom) * 0.5_f32;
        let mut center_page = doc.current_page;
        let mut best_dist = f32::INFINITY;

        ui.add_space(24.0_f32);

        for page_num in 1..=total_pages {
            let page_height = display_width * doc.page_aspect(page_num);
            let page_size = Vec2::new(display_width, page_height);
            let (row_rect, _) =
                ui.allocate_exact_size(Vec2::new(content_width, page_height), Sense::hover());
            let slot_rect = egui::Rect::from_min_size(
                egui::pos2(row_rect.left() + page_x_offset, row_rect.top()),
                page_size,
            );

            let dist = (slot_rect.center().y - viewport_center_y).abs();
            if dist < best_dist {
                best_dist = dist;
                center_page = page_num;
            }

            let is_near_view = slot_rect.bottom() >= clip_top - page_height
                && slot_rect.top() <= clip_bottom + page_height;

            if is_near_view {
                doc.ensure_page_rendered(ctx, engine, page_num, &mut renders_done);
            }

            let is_visible = slot_rect.bottom() >= clip_top - 40.0_f32
                && slot_rect.top() <= clip_bottom + 40.0_f32;

            if is_visible {
                draw_page_slot(ui, slot_rect, doc, page_num, p);
            }

            ui.add_space(PAGE_GAP);
        }

        ui.add_space(16.0_f32);

        center_page
    });

    if output.inner != doc.current_page && !ctx.wants_keyboard_input() {
        doc.current_page = output.inner;
        doc.page_input = output.inner.to_string();
    }
}

fn render_single_page_viewport(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    doc: &mut DocumentSession,
    engine: &PdfEngine,
    p: Palette,
) {
    let page_num = doc.current_page;
    let mut renders_done = 0_usize;
    doc.ensure_page_rendered(ctx, engine, page_num, &mut renders_done);

    // Flip whole page on clear vertical wheel only (ignore pinch zoom & horizontal pans).
    let (wheel_x, wheel_y, cmd_held, zooming) = ctx.input(|i| {
        (
            i.smooth_scroll_delta.x,
            i.smooth_scroll_delta.y,
            i.modifiers.command,
            (i.zoom_delta() - 1.0_f32).abs() > ZOOM_EPSILON,
        )
    });
    let is_vertical_swipe =
        wheel_y.abs() > 12.0_f32 && wheel_y.abs() > wheel_x.abs() * 1.5_f32;
    if !cmd_held && !zooming && is_vertical_swipe {
        if wheel_y < 0.0_f32 && doc.current_page < doc.total_pages {
            doc.set_page(doc.current_page + 1, false);
        } else if wheel_y > 0.0_f32 && doc.current_page > 1 {
            doc.set_page(doc.current_page - 1, false);
        }
    }

    let display_width = BASE_PAGE_WIDTH * doc.zoom;
    let display_size = Vec2::new(display_width, display_width * doc.page_aspect(page_num));
    let viewport_width = ui.available_width().max(1.0_f32);
    let content_width = viewport_width.max(display_width + HORIZONTAL_PADDING * 2.0_f32);
    let page_x_offset = ((content_width - display_width) * 0.5_f32).max(HORIZONTAL_PADDING);

    egui::ScrollArea::both()
        .id_salt("lumapdf_single_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(content_width);
            ui.add_space(28.0_f32);
            let (row_rect, _) =
                ui.allocate_exact_size(Vec2::new(content_width, display_size.y), Sense::hover());
            let slot_rect = egui::Rect::from_min_size(
                egui::pos2(row_rect.left() + page_x_offset, row_rect.top()),
                display_size,
            );
            draw_page_slot(ui, slot_rect, doc, page_num, p);
            ui.add_space(36.0_f32);
        });
}

fn draw_page_slot(
    ui: &egui::Ui,
    rect: egui::Rect,
    doc: &DocumentSession,
    page_num: usize,
    p: Palette,
) {
    let painter = ui.painter();
    let shadow = Shadow {
        offset: egui::vec2(0.0_f32, 4.0_f32),
        blur: 14.0_f32,
        spread: 0.0_f32,
        color: p.page_shadow,
    };
    painter.add(shadow.as_shape(rect, Rounding::same(4.0_f32)));
    painter.rect_filled(rect, Rounding::same(4.0_f32), Color32::WHITE);

    if let Some(cached) = doc.page_cache.get(&page_num) {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0_f32, 0.0_f32), egui::pos2(1.0_f32, 1.0_f32));
        painter.image(cached.texture.id(), rect, uv, Color32::WHITE);
    } else if let Some(err) = doc.render_errors.get(&page_num) {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("Couldn't render page {page_num}: {err}"),
            egui::FontId::proportional(13.0_f32),
            p.error_ink,
        );
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("Page {page_num}"),
            egui::FontId::proportional(13.0_f32),
            p.ink_muted,
        );
    }

    painter.rect_stroke(
        rect,
        Rounding::same(4.0_f32),
        Stroke::new(1.0_f32, p.border_subtle),
    );
}

impl eframe::App for LumaPdfApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);

        let p = self.theme.palette();

        self.render_toolbar(ctx, p);
        self.render_sidebar(ctx, p);

        egui::CentralPanel::default()
            .frame(Frame::none().fill(p.canvas))
            .show(ctx, |ui| {
                if self.document.is_some() {
                    self.render_document_viewport(ctx, ui, p);
                } else {
                    self.render_empty_state(ui, p);
                }
            });
    }
}

fn draw_document_icon(ui: &mut egui::Ui, color: Color32) {
    let size = Vec2::new(42.0, 52.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let stroke = Stroke::new(2.0_f32, color);
    let fold = 12.0;

    let outline = vec![
        rect.left_top() + Vec2::new(3.0, 2.0),
        rect.right_top() + Vec2::new(-fold, 2.0),
        rect.right_top() + Vec2::new(-3.0, fold + 2.0),
        rect.right_bottom() + Vec2::new(-3.0, -2.0),
        rect.left_bottom() + Vec2::new(3.0, -2.0),
        rect.left_top() + Vec2::new(3.0, 2.0),
    ];
    ui.painter().add(egui::Shape::line(outline, stroke));

    let corner = vec![
        rect.right_top() + Vec2::new(-fold, 2.0),
        rect.right_top() + Vec2::new(-fold, fold + 2.0),
        rect.right_top() + Vec2::new(-3.0, fold + 2.0),
    ];
    ui.painter().add(egui::Shape::line(corner, stroke));

    let y1 = rect.top() + 26.0;
    let y2 = rect.top() + 35.0;
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 11.0, y1),
            egui::pos2(rect.right() - 11.0, y1),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 11.0, y2),
            egui::pos2(rect.right() - 17.0, y2),
        ],
        stroke,
    );
}
