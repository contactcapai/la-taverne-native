//! Four bounded image fetches, no credentials, no redirects, no UI-thread I/O.
use eframe::egui;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
const SOURCE_LIMIT: usize = 2 * 1024 * 1024;
const TEXTURE_LIMIT: usize = 32 * 1024 * 1024;
struct Loaded {
    url: String,
    image: Result<egui::ColorImage, String>,
}
struct Entry {
    texture: Option<egui::TextureHandle>,
    bytes: usize,
    touched: Instant,
    failed: Option<Instant>,
}
pub struct RemoteImages {
    entries: BTreeMap<String, Entry>,
    active: BTreeSet<String>,
    sender: Sender<Loaded>,
    receiver: Receiver<Loaded>,
}
impl Default for RemoteImages {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            entries: BTreeMap::new(),
            active: BTreeSet::new(),
            sender,
            receiver,
        }
    }
}
pub fn allowed_image_url(value: &str) -> bool {
    (!crate::model::safe_image(value).is_empty()
        || reqwest::Url::parse(value).is_ok_and(|url| {
            url.scheme() == "https"
                && url.host_str() == Some("wow.zamimg.com")
                && url.username().is_empty()
                && url.password().is_none()
                && url
                    .path()
                    .strip_prefix("/images/wow/icons/large/")
                    .and_then(|s| s.strip_suffix(".jpg"))
                    .is_some_and(|s| {
                        !s.is_empty()
                            && s.len() < 120
                            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
        }))
        && reqwest::Url::parse(value).is_ok_and(|url| {
            url.port().is_none() && url.query().is_none() && url.fragment().is_none()
        })
}
pub fn decode_image(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    if bytes.len() > SOURCE_LIMIT {
        return Err("Image trop volumineuse".into());
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "Image illisible")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(24 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| "Image indisponible ou dimensions excessives")?;
    let image = if image.width() > 512 || image.height() > 512 {
        image.thumbnail(512, 512)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}
fn fetch(url: &str) -> Result<egui::ColorImage, String> {
    if !allowed_image_url(url) {
        return Err("Image non autorisée".into());
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Chargement d’image indisponible")?;
    let response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Image indisponible")?;
    if response
        .content_length()
        .is_some_and(|n| n > SOURCE_LIMIT as u64)
    {
        return Err("Image trop volumineuse".into());
    }
    let mut bytes = Vec::new();
    response
        .take(SOURCE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Image interrompue")?;
    decode_image(&bytes)
}
impl RemoteImages {
    pub fn poll(&mut self, ctx: &egui::Context) {
        for loaded in self.receiver.try_iter() {
            self.active.remove(&loaded.url);
            let entry = match loaded.image {
                Ok(image) => {
                    let bytes = image.pixels.len() * 4;
                    let texture = ctx.load_texture(
                        format!("remote:{}", loaded.url),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    Entry {
                        texture: Some(texture),
                        bytes,
                        touched: Instant::now(),
                        failed: None,
                    }
                }
                Err(_) => Entry {
                    texture: None,
                    bytes: 0,
                    touched: Instant::now(),
                    failed: Some(Instant::now()),
                },
            };
            self.entries.insert(loaded.url, entry);
        }
        while self.entries.len() > 64
            || self.entries.values().map(|e| e.bytes).sum::<usize>() > TEXTURE_LIMIT
        {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.touched)
                .map(|(k, _)| k.clone());
            if let Some(key) = oldest {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, url: &str, size: egui::Vec2) -> egui::Response {
        self.poll(ui.ctx());
        let allowed = allowed_image_url(url);
        if allowed {
            if let Some(entry) = self.entries.get_mut(url) {
                entry.touched = Instant::now();
                if let Some(texture) = &entry.texture {
                    return ui.add(egui::Image::new(texture).fit_to_exact_size(size));
                }
            }
            let should_retry = self.entries.get(url).is_none_or(|entry| {
                entry
                    .failed
                    .is_some_and(|when| when.elapsed() > Duration::from_secs(60))
            });
            if should_retry && self.active.len() < 4 && !self.active.contains(url) {
                self.active.insert(url.into());
                let url = url.to_string();
                let sender = self.sender.clone();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let image = fetch(&url);
                    let _ = sender.send(Loaded { url, image });
                    ctx.request_repaint();
                });
            }
        }
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 4.0, egui::Color32::from_rgb(29, 48, 52));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "◇",
            egui::FontId::proportional(size.y.min(24.0)),
            egui::Color32::from_rgb(139, 163, 159),
        );
        response.on_hover_text(if allowed {
            "Image en cours de chargement ou indisponible"
        } else {
            "Image non disponible"
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addon_icon_urls_are_limited_to_the_exact_cdn_directory() {
        assert!(allowed_image_url(
            "https://wow.zamimg.com/images/wow/icons/large/inv_misc_bag_01.jpg"
        ));
        for url in [
            "https://wow.zamimg.com.evil.test/images/wow/icons/large/test.jpg",
            "https://wow.zamimg.com/images/other.jpg",
            "https://wow.zamimg.com/images/wow/icons/large/test.jpg?x=1",
            "https://user@wow.zamimg.com/images/wow/icons/large/test.jpg",
            "https://wow.zamimg.com/images/wow/icons/large/../secret.jpg",
        ] {
            assert!(!allowed_image_url(url));
        }
    }
    #[test]
    fn restricts_remote_urls() {
        assert!(allowed_image_url(
            "https://render.worldofwarcraft.com/eu/icons/icon.jpg"
        ));
        for url in [
            "http://render.worldofwarcraft.com/x",
            "https://evilblizzard.com/x",
            "https://user:password@render.worldofwarcraft.com/x",
            "https://render.worldofwarcraft.com:8443/x",
            "https://render.worldofwarcraft.com/x?secret=yes",
            "file:///C:/private",
        ] {
            assert!(!allowed_image_url(url), "{url}")
        }
    }
    #[test]
    fn rejects_oversized_sources_and_decode_bombs() {
        assert!(decode_image(&vec![0; SOURCE_LIMIT + 1]).is_err());
        let image = image::RgbImage::new(2049, 1);
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        assert!(decode_image(bytes.get_ref()).is_err())
    }
}
