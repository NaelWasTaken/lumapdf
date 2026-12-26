use std::path::Path;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use pdfium_render::prelude::*;

pub struct DocumentMetadata {
    pub total_pages: usize,
    pub outline: Vec<(String, usize)>,
    /// Height / width ratio per page (0-indexed) for accurate placeholder layout.
    pub page_aspects: Vec<f32>,
}

pub struct PdfEngine {
    pdfium: Pdfium,
}

impl PdfEngine {
    pub fn load_from_exe_dir() -> Result<Self, String> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));

        let bindings = exe_dir
            .as_deref()
            .and_then(|dir| {
                Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(dir)).ok()
            })
            .or_else(|| Pdfium::bind_to_system_library().ok())
            .ok_or_else(|| {
                "pdfium.dll was not found next to lumapdf.exe. Keep both files in the same folder."
                    .to_owned()
            })?;

        Ok(Self {
            pdfium: Pdfium::new(bindings),
        })
    }

    pub fn document_info(&self, path: &Path) -> Result<DocumentMetadata, String> {
        let doc = self
            .pdfium
            .load_pdf_from_file(path, None)
            .map_err(|err| format!("Couldn't open PDF: {err}"))?;

        let total_pages = doc.pages().len() as usize;
        if total_pages == 0 {
            return Err("This PDF has no pages.".to_owned());
        }

        let mut page_aspects = Vec::with_capacity(total_pages);
        for page in doc.pages().iter() {
            let w = page.width().value;
            let h = page.height().value;
            let aspect = if w > 0.0_f32 && h > 0.0_f32 {
                (h / w).clamp(0.25_f32, 4.0_f32)
            } else {
                1.414_f32
            };
            page_aspects.push(aspect);
        }

        let mut outline = Vec::new();
        for bookmark in doc.bookmarks().iter() {
            if outline.len() >= 300 {
                break;
            }
            if let (Some(title), Some(page_index)) = (
                bookmark.title(),
                bookmark.destination().and_then(|d| d.page_index().ok()),
            ) {
                outline.push((title, page_index as usize + 1));
            }
        }

        Ok(DocumentMetadata {
            total_pages,
            outline,
            page_aspects,
        })
    }

    pub fn render_page_texture(
        &self,
        ctx: &egui::Context,
        path: &Path,
        page_number: usize,
        zoom: f32,
        pixels_per_point: f32,
    ) -> Result<TextureHandle, String> {
        let doc = self
            .pdfium
            .load_pdf_from_file(path, None)
            .map_err(|err| format!("Couldn't open PDF: {err}"))?;

        let page_index = page_number.saturating_sub(1) as u16;
        let page = doc
            .pages()
            .get(page_index)
            .map_err(|err| format!("Couldn't read page {page_number}: {err}"))?;

        let target_width = (680.0_f32 * zoom * pixels_per_point)
            .round()
            .clamp(320.0_f32, 2800.0_f32) as i32;

        let config = PdfRenderConfig::new()
            .set_target_width(target_width)
            .use_print_quality(true);

        let bitmap = page
            .render_with_config(&config)
            .map_err(|err| format!("Failed to render page {page_number}: {err}"))?;

        let width = bitmap.width() as usize;
        let height = bitmap.height() as usize;
        let rgba = bitmap.as_rgba_bytes();

        let image = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
        Ok(ctx.load_texture(
            format!("pdf_page_{page_number}"),
            image,
            TextureOptions::LINEAR,
        ))
    }
}
