use crate::protocol::{ChatImage, IMAGE_BYTES};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
    path::PathBuf,
    sync::mpsc,
};

const INPUT_LIMIT: usize = 12 * 1024 * 1024;
pub fn compress(image: image::DynamicImage) -> Result<ChatImage, String> {
    if image.width() == 0
        || image.height() == 0
        || u64::from(image.width()) * u64::from(image.height()) > 24_000_000
    {
        return Err("Image trop grande (24 millions de pixels maximum).".into());
    }
    let mut rgb = if image.width().max(image.height()) > 1600 {
        image.thumbnail(1600, 1600).to_rgb8()
    } else {
        image.to_rgb8()
    };
    loop {
        for quality in [88, 74, 58] {
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality)
                .encode_image(&rgb)
                .map_err(|_| "Compression impossible")?;
            if jpeg.len() <= IMAGE_BYTES {
                return Ok(ChatImage {
                    jpeg: STANDARD.encode(jpeg),
                    width: rgb.width(),
                    height: rgb.height(),
                });
            }
        }
        if rgb.width().max(rgb.height()) <= 400 {
            return Err("Impossible d’alléger cette image.".into());
        }
        if rgb.width().max(rgb.height()) > 1000 {
            rgb = image::DynamicImage::ImageRgb8(rgb)
                .thumbnail(1000, 1000)
                .to_rgb8();
        }
        // Each next attempt must make progress, including noisy images below 1000px.
        rgb = image::imageops::resize(
            &rgb,
            (rgb.width() * 3 / 4).max(1),
            (rgb.height() * 3 / 4).max(1),
            image::imageops::FilterType::Triangle,
        );
    }
}
fn decode(bytes: &[u8], max: u32) -> Result<image::DynamicImage, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "Image illisible")?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
    ) {
        return Err("Utilise une image PNG, JPEG ou WebP.".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(max);
    limits.max_image_height = Some(max);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|_| "Image illisible ou dimensions excessives.".into())
}
pub fn from_file(path: PathBuf) -> Result<ChatImage, String> {
    let file = std::fs::File::open(path).map_err(|_| "Impossible de lire l’image.")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= INPUT_LIMIT as u64)
    {
        return Err("Choisis une image de moins de 12 Mo.".into());
    }
    let mut bytes = Vec::new();
    file.take(INPUT_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Lecture interrompue")?;
    if bytes.len() > INPUT_LIMIT {
        return Err("Image trop volumineuse.".into());
    }
    compress(decode(&bytes, 8192)?)
}
fn clipboard_image() -> Result<Option<ChatImage>, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|_| "Presse-papiers indisponible.")?;
    let image = match clipboard.get_image() {
        Ok(image) => image,
        Err(arboard::Error::ContentNotAvailable) => return Ok(None),
        Err(_) => return Err("Impossible de lire l’image du presse-papiers.".into()),
    };
    if image.width > 8192
        || image.height > 8192
        || image.width.saturating_mul(image.height) > 24_000_000
    {
        return Err("Capture trop grande (24 millions de pixels maximum).".into());
    }
    let rgba = image::RgbaImage::from_raw(
        image.width as u32,
        image.height as u32,
        image.bytes.into_owned(),
    )
    .ok_or("Image invalide")?;
    compress(image::DynamicImage::ImageRgba8(rgba)).map(Some)
}
fn pixels(image: &ChatImage, size: u32) -> Result<egui::ColorImage, String> {
    if !image.valid() {
        return Err("Image reçue invalide.".into());
    }
    let bytes = STANDARD.decode(&image.jpeg).map_err(|_| "Image invalide")?;
    let decoded = decode(&bytes, 1600)?;
    if decoded.width() != image.width || decoded.height() != image.height {
        return Err("Dimensions de l’image invalides.".into());
    }
    let rgba = if decoded.width().max(decoded.height()) > size {
        decoded.thumbnail(size, size).into_rgba8()
    } else {
        decoded.into_rgba8()
    };
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}
type Prepared = Result<Option<ChatImage>, String>;
type Decoded = Result<egui::ColorImage, String>;
#[derive(Default)]
pub struct ChatImages {
    pub draft: Option<ChatImage>,
    pub error: String,
    preparing: Option<mpsc::Receiver<Prepared>>,
    loading: Option<(String, bool, mpsc::Receiver<Decoded>)>,
    textures: BTreeMap<String, Option<egui::TextureHandle>>,
    zoom: Option<egui::TextureHandle>,
    zoom_open: bool,
    pending_zoom: Option<ChatImage>,
    actual_size: bool,
    paste_down: bool,
}
impl ChatImages {
    pub fn busy(&self) -> bool {
        self.preparing.is_some()
    }
    fn prepare(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Prepared + Send + 'static) {
        if self.busy() {
            return;
        }
        self.error.clear();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.preparing = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    pub fn file(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.prepare(ctx, move || from_file(path).map(Some));
    }
    pub fn paste(&mut self, ctx: &egui::Context) {
        self.prepare(ctx, clipboard_image);
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.preparing.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.preparing = None;
            match result {
                Ok(Some(image)) => self.draft = Some(image),
                Ok(None) => {}
                Err(e) => self.error = e,
            }
        }
        if let Some(result) = self
            .loading
            .as_ref()
            .and_then(|(_, _, rx)| rx.try_recv().ok())
        {
            let (key, zoom, _) = self.loading.take().unwrap();
            match result {
                Ok(pixels) => {
                    let texture = ctx.load_texture(&key, pixels, egui::TextureOptions::LINEAR);
                    if zoom && self.pending_zoom.is_none() {
                        self.zoom = Some(texture);
                    } else if !zoom {
                        if self.textures.len() >= 16 {
                            self.textures.clear();
                        }
                        self.textures.insert(key, Some(texture));
                    }
                }
                Err(e) => {
                    self.error = e;
                    self.textures.insert(key, None);
                    if zoom && self.pending_zoom.is_none() {
                        self.zoom_open = false;
                    }
                }
            }
        }
        if self.loading.is_none() && self.zoom_open {
            if let Some(image) = self.pending_zoom.take() {
                let key = format!("chat-zoom:{:x}", Sha256::digest(image.jpeg.as_bytes()));
                self.load(ctx, key, image, true);
            }
        }
    }
    pub fn open_image(&mut self, image: ChatImage) {
        self.zoom = None;
        self.zoom_open = true;
        self.actual_size = false;
        self.pending_zoom = Some(image);
    }
    // egui-winit consumes Ctrl+V before emitting a key event when no text is in
    // the clipboard. Only inspect this chord while our message editor is focused.
    pub fn paste_shortcut(&mut self, ctx: &egui::Context, editor_focused: bool) {
        let focused = editor_focused && ctx.input(|i| i.focused);
        #[cfg(windows)]
        let down = focused
            && unsafe {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
                GetAsyncKeyState(0x11) < 0 && GetAsyncKeyState(0x56) < 0
            };
        #[cfg(not(windows))]
        let down = focused && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V));
        if down && !self.paste_down {
            self.paste(ctx);
        }
        self.paste_down = down;
        if focused {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
    fn load(&mut self, ctx: &egui::Context, key: String, image: ChatImage, zoom: bool) {
        if self.loading.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.loading = Some((key, zoom, rx));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(pixels(&image, if zoom { 1600 } else { 400 }));
            ctx.request_repaint();
        });
    }
    pub fn show(&mut self, ui: &mut egui::Ui, image: &ChatImage, max_height: f32) {
        let key = format!("chat-image:{:x}", Sha256::digest(image.jpeg.as_bytes()));
        let size = egui::vec2(image.width as f32, image.height as f32);
        let size = size
            * (ui.available_width().min(400.) / size.x)
                .min(max_height / size.y)
                .min(1.);
        if let Some(Some(texture)) = self.textures.get(&key) {
            if ui
                .add(
                    egui::Image::new(texture)
                        .fit_to_exact_size(size)
                        .sense(egui::Sense::click()),
                )
                .on_hover_text("Agrandir l’image")
                .on_hover_cursor(egui::CursorIcon::ZoomIn)
                .clicked()
            {
                self.open_image(image.clone());
                ui.ctx().request_repaint();
            }
        } else if self.textures.contains_key(&key) {
            ui.label("Image indisponible");
        } else {
            ui.allocate_space(size);
            self.load(ui.ctx(), key, image.clone(), false);
        }
    }
    pub fn viewer(&mut self, ctx: &egui::Context) {
        if self.zoom_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.zoom_open = false;
        }
        if self.zoom_open {
            egui::Window::new("Image partagée")
                .open(&mut self.zoom_open)
                .frame(crate::ui_theme::dialog_frame())
                .resizable(true)
                .collapsible(false)
                .default_pos(ctx.content_rect().center() - egui::vec2(410., 260.))
                .default_size([820., 520.])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.actual_size, false, "Adapter à la fenêtre");
                        ui.selectable_value(&mut self.actual_size, true, "Taille réelle · 100 %");
                        ui.small("Échap pour fermer");
                    });
                    ui.separator();
                    if let Some(texture) = &self.zoom {
                        if self.actual_size {
                            egui::ScrollArea::both()
                                .max_height(ui.available_height())
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Image::new(texture)
                                            .fit_to_exact_size(texture.size_vec2()),
                                    );
                                });
                        } else {
                            let available = ui.available_size().max(egui::vec2(100., 100.));
                            let ratio = (available.x / texture.size_vec2().x)
                                .min(available.y / texture.size_vec2().y);
                            ui.add(
                                egui::Image::new(texture)
                                    .fit_to_exact_size(texture.size_vec2() * ratio),
                            );
                        }
                    } else {
                        ui.spinner();
                    }
                });
        } else {
            self.zoom = None;
            self.pending_zoom = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clicking_while_a_thumbnail_loads_still_opens_the_selected_image() {
        let ctx = egui::Context::default();
        let image = compress(image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 16))).unwrap();
        let (tx, rx) = mpsc::sync_channel(1);
        let mut state = ChatImages::default();
        state.loading = Some(("thumbnail".into(), false, rx));
        state.open_image(image.clone());
        assert!(state.zoom_open);
        assert!(state.pending_zoom.is_some());
        tx.send(pixels(&image, 400)).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while state.zoom.is_none() {
            state.poll(&ctx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(state.zoom.as_ref().unwrap().size(), [32, 16]);
        assert!(state.pending_zoom.is_none());
    }
    #[test]
    fn capture_is_bounded_and_decodable() {
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(3000, 1800, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 251) as u8, ((x * y) % 251) as u8])
        }));
        let ready = compress(image).unwrap();
        assert!(ready.valid());
        assert!(STANDARD.decode(&ready.jpeg).unwrap().len() <= IMAGE_BYTES);
        assert!(pixels(&ready, 400).is_ok());
        let mut wrong = ready.clone();
        wrong.width += 1;
        assert!(pixels(&wrong, 400).is_err());
        assert!(decode(b"not an image", 8192).is_err());
    }
}
