use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Align2, Color32, Frame, Key, Layout, Margin, RichText, Rounding, Sense, Shadow,
    Stroke, TextureHandle, Vec2,
};

use crate::pdf_engine::PdfEngine;
use crate::theme::{
    self, Palette, ReaderTheme, RADIUS_CARD, RADIUS_CONTROL, SIDEBAR_WIDTH, TOOLBAR_HEIGHT,
};

const MAX_RECENT_FILES: usize = 5;
const MIN_ZOOM: f32 = 0.5;
const MAX_ZOOM: f32 = 3.0;
const ZOOM_STEP: f32 = 0.1;

#[derive(Debug, Clone)]
struct RecentEntry {
    path: PathBuf,
    display_name: String,
    page_count_label: String,
}

struct DocumentSession {
    path: PathBuf,
    file_name: String,
    current_page: usize,
    total_pages: usize,
    page_input: String,
    zoom: f32,
    outline: Vec<(String, usize)>,
    rendered_key: Option<(usize, u32)>,
    page_texture: Option<TextureHandle>,
    render_error: Option<String>,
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

        let (total_pages, outline) = engine.document_info(&path)?;

        Ok(Self {
            path,
            file_name,
            current_page: 1,
            total_pages,
            page_input: "1".to_owned(),
            zoom: 1.0,
            outline,
            rendered_key: None,
            page_texture: None,
            render_error: None,
        })
    }

    fn set_page(&mut self, page: usize) {
        let clamped = page.clamp(1, self.total_pages);
        if self.current_page != clamped {
            self.current_page = clamped;
            self.page_input = clamped.to_string();
            self.rendered_key = None;
        }
    }

    fn set_zoom(&mut self, zoom: f32) {
        let clamped = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if (self.zoom - clamped).abs() > f32::EPSILON {
            self.zoom = clamped;
        }
    }

    fn ensure_page_rendered(&mut self, ctx: &egui::Context, engine: &PdfEngine) {
        let zoom_key = (self.zoom * 100.0_f32).round() as u32;
        let key = (self.current_page, zoom_key);
        if self.rendered_key == Some(key) {
            return;
        }

        let ppp = ctx.pixels_per_point();
        match engine.render_page_texture(ctx, &self.path, self.current_page, self.zoom, ppp) {
            Ok(texture) => {
                self.page_texture = Some(texture);
                self.render_error = None;
                self.rendered_key = Some(key);
            }
            Err(err) => {
                self.page_texture = None;
                self.render_error = Some(err);
                self.rendered_key = Some(key);
            }
        }
    }
}

pub struct LumaPdfApp {
    theme: ReaderTheme,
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
        let theme = ReaderTheme::Light;
        theme::apply_theme(&cc.egui_ctx, theme);

        let (pdf_engine, error_message) = match PdfEngine::load_from_exe_dir() {
            Ok(engine) => (Some(engine), None),
            Err(err) => (None, Some(err)),
        };

        let mut app = Self {
            theme,
            pdf_engine,
            document: None,
            recent_files: Vec::new(),
            sidebar_open: false,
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

    fn set_theme(&mut self, ctx: &egui::Context, theme: ReaderTheme) {
        if self.theme != theme {
            self.theme = theme;
            theme::apply_theme(ctx, theme);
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
        self.sidebar_open = false;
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
            scroll_zoom_delta,
            esc,
            prev,
            next,
        ) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let scroll_zoom = if cmd { i.smooth_scroll_delta.y } else { 0.0 };
            (
                cmd && i.key_pressed(Key::O),
                cmd && i.key_pressed(Key::B),
                cmd && i.key_pressed(Key::F),
                cmd && i.key_pressed(Key::Num0),
                cmd && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)),
                cmd && i.key_pressed(Key::Minus),
                scroll_zoom,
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

        if let Some(doc) = self.document.as_mut() {
            if toggle_sidebar {
                self.sidebar_open = !self.sidebar_open;
            }
            if toggle_search {
                self.search_open = true;
                self.focus_search_next_frame = true;
            }
            if reset_zoom {
                doc.set_zoom(1.0);
            }
            if zoom_in {
                doc.set_zoom(doc.zoom + ZOOM_STEP);
            }
            if zoom_out {
                doc.set_zoom(doc.zoom - ZOOM_STEP);
            }
            if scroll_zoom_delta.abs() > 0.1 {
                doc.set_zoom(doc.zoom + (scroll_zoom_delta * 0.002));
            }
            if prev && doc.current_page > 1 {
                doc.set_page(doc.current_page - 1);
            }
            if next && doc.current_page < doc.total_pages {
                doc.set_page(doc.current_page + 1);
            }
        }
    }

    fn render_toolbar(&mut self, ctx: &egui::Context, p: Palette) {
        let mut pending_open = false;
        let mut pending_close = false;
        let mut pending_theme: Option<ReaderTheme> = None;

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
                        // Left group: sidebar toggle + page steppers
                        let sidebar_btn = ui
                            .selectable_label(self.sidebar_open, "Sidebar")
                            .on_hover_text("Toggle outline (Ctrl+B)");
                        if sidebar_btn.clicked() {
                            self.sidebar_open = !self.sidebar_open;
                        }

                        if ui
                            .add_enabled(doc.current_page > 1, egui::Button::new("‹"))
                            .on_hover_text("Previous page")
                            .clicked()
                        {
                            doc.set_page(doc.current_page - 1);
                        }
                        if ui
                            .add_enabled(
                                doc.current_page < doc.total_pages,
                                egui::Button::new("›"),
                            )
                            .on_hover_text("Next page")
                            .clicked()
                        {
                            doc.set_page(doc.current_page + 1);
                        }

                        // Right group anchored cleanly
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

                            // Center group: safely constrained left-to-right to avoid overlap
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
                                        doc.set_page(parsed);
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
                                    doc.set_zoom(1.0);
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
        if let Some(theme) = pending_theme {
            self.set_theme(ctx, theme);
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
                    .inner_margin(Margin::symmetric(14.0, 16.0)),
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
                if let Some(page) = clicked_page {
                    doc.set_page(page);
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

        doc.ensure_page_rendered(ctx, engine);

        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);

                    if let Some(texture) = doc.page_texture.as_ref() {
                        let tex_size = texture.size_vec2();
                        let aspect = if tex_size.x > 0.0_f32 {
                            tex_size.y / tex_size.x
                        } else {
                            1.414_f32
                        };
                        let display_width = 680.0_f32 * doc.zoom;
                        let display_size = Vec2::new(display_width, display_width * aspect);

                        Frame::none()
                            .fill(Color32::WHITE)
                            .stroke(Stroke::new(1.0_f32, p.border_subtle))
                            .rounding(Rounding::same(4.0))
                            .shadow(Shadow {
                                offset: egui::vec2(0.0, 6.0),
                                blur: 20.0,
                                spread: 0.0,
                                color: p.page_shadow,
                            })
                            .show(ui, |ui| {
                                ui.image(egui::load::SizedTexture::new(texture.id(), display_size));
                            });
                    } else if let Some(err) = &doc.render_error {
                        Frame::none()
                            .fill(p.surface)
                            .stroke(Stroke::new(1.0_f32, p.border_subtle))
                            .rounding(Rounding::same(RADIUS_CARD))
                            .inner_margin(Margin::symmetric(32.0, 28.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new("Couldn't render page").strong().color(p.error_ink));
                                ui.add_space(6.0);
                                ui.label(RichText::new(err).small().color(p.ink_muted));
                            });
                    }

                    ui.add_space(36.0);
                });
            });
    }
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
