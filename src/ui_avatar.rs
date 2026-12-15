//! Native portrait importing. Only the centered, resized thumbnail is shared.
use crate::App;
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui;
use std::io::Cursor;
impl App {
    pub(crate) fn avatar_controls(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.label("Importer mon image");
        ui.add(
            egui::TextEdit::singleline(&mut self.avatar_path)
                .hint_text("Chemin d’une image PNG, JPEG ou WebP"),
        );
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.file_picker.is_pending() && self.avatar_import.is_none(),
                    egui::Button::new("Choisir une image…"),
                )
                .clicked()
            {
                self.file_picker
                    .request(crate::file_picker::PickerKind::Avatar);
            }
            if ui
                .add_enabled(
                    self.avatar_import.is_none(),
                    egui::Button::new("Importer et recadrer"),
                )
                .clicked()
            {
                self.begin_avatar_import();
            }
            if self.avatar_import.is_some() {
                ui.spinner();
                ui.label("Préparation du portrait…");
            }
        });
        ui.label("PNG, JPEG ou WebP · 10 Mo maximum · recadrage carré centré.");
        self.refresh_avatar_textures(ui.ctx());
        if let Some(texture) = self.textures.get(&self.data.settings.avatar) {
            ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(90., 90.)));
        }
    }
    pub(crate) fn begin_avatar_import(&mut self) {
        if self.avatar_import.is_some() {
            return;
        }
        let path = std::path::PathBuf::from(self.avatar_path.trim());
        if path.as_os_str().is_empty() {
            self.status = "Choisissez une image PNG, JPEG ou WebP.".into();
            return;
        }
        self.avatar_import = Some(import_worker(path));
        self.status = "Préparation du portrait…".into();
    }
    pub(crate) fn refresh_avatar_textures(&mut self, ctx: &egui::Context) {
        let avatars = std::iter::once(self.data.settings.avatar.clone())
            .chain(self.people.iter().map(|p| p.profile.avatar.clone()))
            .collect::<Vec<_>>();
        for avatar in avatars {
            if self.textures.contains_key(&avatar)
                || avatar.len() > 15000
                || self.textures.len() > 160
            {
                continue;
            }
            let Some(raw) = avatar.strip_prefix("data:image/jpeg;base64,") else {
                continue;
            };
            let Ok(bytes) = STANDARD.decode(raw) else {
                continue;
            };
            let Ok(reader) = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format()
            else {
                continue;
            };
            let Ok((width, height)) = reader.into_dimensions() else {
                continue;
            };
            if width > 256 || height > 256 || width == 0 || height == 0 {
                continue;
            }
            let Ok(img) = image::load_from_memory(&bytes) else {
                continue;
            };
            let img = img.to_rgba8();
            let color = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            self.textures.insert(
                avatar,
                ctx.load_texture("portrait-importé", color, Default::default()),
            );
        }
    }
}

/// What a built-in portrait is shared as. The six first go by name. The later ones go as a
/// small picture, like an imported portrait: clients and servers older than them check the name
/// against their own list and would refuse an unknown one.
pub(crate) fn shared_portrait(avatar: &'static crate::avatars::Avatar) -> &'static str {
    if avatar.known_by_name() {
        return avatar.key;
    }
    static SHARED: std::sync::OnceLock<Vec<(&'static str, String)>> = std::sync::OnceLock::new();
    SHARED
        .get_or_init(|| {
            crate::avatars::ALL
                .iter()
                .filter(|a| !a.known_by_name())
                .map(|a| (a.key, small_jpeg(a.bytes).unwrap_or_default()))
                .collect()
        })
        .iter()
        .find(|(key, _)| *key == avatar.key)
        .map_or("", |(_, shared)| shared.as_str())
}
/// A square JPEG within the sharing limit, as large and as fine as it allows.
fn small_jpeg(bytes: &[u8]) -> Option<String> {
    let image = image::load_from_memory(bytes).ok()?;
    for (side, quality) in [(128, 70), (128, 55), (112, 55), (96, 50), (80, 45)] {
        let small = image.resize_to_fill(side, side, image::imageops::FilterType::Triangle).to_rgb8();
        let mut encoded = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, quality)
            .encode(small.as_raw(), side, side, image::ExtendedColorType::Rgb8)
            .ok()?;
        let shared = format!("data:image/jpeg;base64,{}", STANDARD.encode(encoded));
        if shared.len() <= 15000 {
            return Some(shared);
        }
    }
    None
}
const MAX_SOURCE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_DECODE_BYTES: u64 = 64 * 1024 * 1024;
fn image_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    limits
}
fn validate_image(width: u32, height: u32, decoded_bytes: u64) -> Result<(), String> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err("Dimensions d’image non prises en charge (8192 pixels maximum).".into());
    }
    if decoded_bytes == 0 || decoded_bytes > MAX_DECODE_BYTES {
        return Err("Image trop grande une fois ouverte (64 Mo maximum).".into());
    }
    Ok(())
}
fn import_worker(path: std::path::PathBuf) -> std::sync::mpsc::Receiver<Result<String, String>> {
    let (tx, receiver) = std::sync::mpsc::sync_channel(1);
    let failed = tx.clone();
    if std::thread::Builder::new()
        .name("taverne-avatar-import".into())
        .spawn(move || {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| import_path(&path)))
                    .unwrap_or_else(|_| Err("Cette image ne peut pas être ouverte.".into()));
            let _ = tx.send(result);
        })
        .is_err()
    {
        let _ = failed.send(Err(
            "Impossible de préparer cette image pour le moment.".into()
        ));
    }
    receiver
}
fn import_path(path: &std::path::Path) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|_| "Image indisponible")?;
    let metadata = file.metadata().map_err(|_| "Image illisible")?;
    if !metadata.is_file() {
        return Err("Choisissez un fichier image.".into());
    }
    if metadata.len() > MAX_SOURCE_BYTES {
        return Err("Image trop grande : 10 Mo maximum.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_SOURCE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Lecture de l’image interrompue")?;
    if bytes.len() as u64 > MAX_SOURCE_BYTES {
        return Err("Image trop grande : 10 Mo maximum.".into());
    }
    thumbnail(&bytes)
}
fn thumbnail(bytes: &[u8]) -> Result<String, String> {
    use image::ImageDecoder;
    if bytes.len() as u64 > MAX_SOURCE_BYTES {
        return Err("Image trop grande : 10 Mo maximum.".into());
    }
    let format =
        image::guess_format(bytes).map_err(|_| "Choisissez une image PNG, JPEG ou WebP.")?;
    if !matches!(
        format,
        image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
    ) {
        return Err("Choisissez une image PNG, JPEG ou WebP.".into());
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(image_limits());
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| "Image illisible ou dimensions trop grandes (8192 pixels maximum).")?;
    let (width, height) = decoder.dimensions();
    validate_image(width, height, decoder.total_bytes())?;
    // Reserve the output buffer within the decoder budget, matching ImageReader::decode.
    let mut budget = image_limits();
    budget
        .reserve(decoder.total_bytes())
        .map_err(|_| "Image trop grande une fois ouverte (64 Mo maximum).")?;
    decoder
        .set_limits(budget)
        .map_err(|_| "Image trop grande une fois ouverte (64 Mo maximum).")?;
    let image = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| "Cette image ne peut pas être ouverte.")?
        .resize_to_fill(128, 128, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let mut encoded = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 70)
        .encode(image.as_raw(), 128, 128, image::ExtendedColorType::Rgb8)
        .map_err(|_| "Préparation du portrait impossible")?;
    let avatar = format!("data:image/jpeg;base64,{}", STANDARD.encode(encoded));
    if avatar.len() > 15000 {
        return Err("La miniature dépasse la limite de partage.".into());
    }
    Ok(avatar)
}
#[cfg(test)]
mod tests {
    use super::*;
    struct FileFixture(std::path::PathBuf);
    impl FileFixture {
        fn new(bytes: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "taverne-portrait-fixture-{}.png",
                uuid::Uuid::new_v4()
            ));
            std::fs::write(&path, bytes).unwrap();
            Self(path)
        }
    }
    impl Drop for FileFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    fn wide_png() -> Vec<u8> {
        let image = image::RgbImage::from_fn(320, 160, |x, _| {
            if x < 80 {
                image::Rgb([255, 0, 0])
            } else if x >= 240 {
                image::Rgb([0, 0, 255])
            } else {
                image::Rgb([0, 255, 0])
            }
        });
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }
    #[test]
    fn background_worker_center_crops_and_encodes_small_shared_jpeg() {
        let file = FileFixture::new(&wide_png());
        let worker = import_worker(file.0.clone());
        let avatar = worker
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap()
            .unwrap();
        assert!(avatar.len() < 15000);
        let bytes = STANDARD
            .decode(avatar.strip_prefix("data:image/jpeg;base64,").unwrap())
            .unwrap();
        let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), (128, 128));
        for (x, y) in [(1, 64), (64, 64), (126, 64)] {
            let p = image.get_pixel(x, y);
            assert!(
                p[1] > p[0].saturating_add(100) && p[1] > p[2].saturating_add(100),
                "Unexpected crop pixel {p:?}"
            );
        }
    }
    #[test]
    fn every_built_in_portrait_is_shared_in_a_form_older_versions_accept() {
        for avatar in crate::avatars::ALL {
            let shared = shared_portrait(avatar);
            assert!(!shared.is_empty(), "{}", avatar.key);
            let profile = crate::protocol::Profile {
                name: "Groki".into(),
                avatar: shared.into(),
                ..Default::default()
            };
            assert!(profile.validate(), "{}", avatar.key);
        }
    }
    #[test]
    fn unsupported_format_and_corrupt_image_are_rejected() {
        assert!(thumbnail(b"GIF89a-not-supported")
            .unwrap_err()
            .contains("PNG, JPEG ou WebP"));
        assert!(thumbnail(b"not-an-image").is_err());
    }
    #[test]
    fn size_limit_is_checked_in_worker_before_read_or_decode() {
        let file = FileFixture::new(&[]);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&file.0)
            .unwrap()
            .set_len(MAX_SOURCE_BYTES + 1)
            .unwrap();
        let result = import_worker(file.0.clone())
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(result.unwrap_err().contains("10 Mo"));
    }
    #[test]
    fn dimensions_and_decoder_budget_are_bounded_without_large_allocations() {
        assert!(validate_image(8193, 1, 32772).is_err());
        assert!(validate_image(0, 32, 0).is_err());
        assert!(validate_image(8192, 8192, 8192 * 8192 * 4).is_err());
        assert!(validate_image(4000, 3000, 4000 * 3000 * 3).is_ok());
        assert_eq!(image_limits().max_alloc, Some(64 * 1024 * 1024));
    }
    #[test]
    fn decoder_rejects_oversized_header_dimensions() {
        let image = image::RgbImage::new(8193, 1);
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        assert!(thumbnail(bytes.get_ref()).is_err());
    }
}
