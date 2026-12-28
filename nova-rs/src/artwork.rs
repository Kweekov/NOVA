//! Match only local, square image files to the artwork supplied by Windows.
// No titles leave the machine and Yandex's cache is never modified.
use image::{DynamicImage, GenericImageView, ImageReader};
use std::{
    fs,
    io::Read,
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
type Bytes = Arc<Vec<u8>>;
type Stamp = Vec<u8>;
fn stamp(img: &DynamicImage) -> Stamp {
    img.thumbnail_exact(20, 20).to_rgb8().into_raw()
}
fn matches(a: &[u8], b: &[u8]) -> bool {
    a.len() == 1200
        && b.len() == a.len()
        && a.iter()
            .zip(b)
            .map(|(&l, &r)| u32::from(l.abs_diff(r)).pow(2))
            .sum::<u32>()
            < 1200 * 81
}
fn candidate(path: &Path, reference: &Stamp, min: u32) -> Option<(u32, Bytes)> {
    let mut f = fs::File::open(path).ok()?;
    let mut header = [0; 12];
    f.read_exact(&mut header).ok()?;
    if !(header.starts_with(b"\xff\xd8\xff")
        || header.starts_with(b"\x89PNG")
        || (header.starts_with(b"RIFF") && &header[8..] == b"WEBP"))
    {
        return None;
    }
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w != h || w <= min || w > 2500 {
        return None;
    }
    let mut bytes = header.to_vec();
    f.take(6 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
    let image = image::load_from_memory(&bytes).ok()?;
    if image.dimensions() != (w, h) || !matches(reference, &stamp(&image)) {
        return None;
    }
    Some((w, Arc::new(bytes)))
}
pub fn better(raw: &[u8]) -> Option<Bytes> {
    let img = image::load_from_memory(raw).ok()?;
    let (mut width, height) = img.dimensions();
    if width >= 800 || width != height {
        return None;
    }
    let reference = stamp(&img);
    let home = std::env::var_os("APPDATA")?;
    let root = Path::new(&home).join("YandexMusic/Cache/Cache_Data");
    let mut files = fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            if !name.starts_with("f_") || !entry.file_type().ok()?.is_file() {
                return None;
            }
            let meta = entry.metadata().ok()?;
            if !(4096..=6 * 1024 * 1024).contains(&meta.len()) {
                return None;
            }
            Some((std::cmp::Reverse(meta.modified().ok()?), entry.path()))
        })
        .collect::<Vec<_>>();
    files.sort_unstable();
    let mut result = None;
    for (_, path) in files.into_iter().take(100) {
        if let Some((w, img)) = candidate(&path, &reference, width) {
            width = w;
            result = Some(img);
            if w >= 600 {
                break;
            }
        }
    }
    result
}
#[derive(Default)]
pub struct Artwork {
    id: Option<u64>,
    best: Option<Bytes>,
    job: Option<mpsc::Receiver<Option<Bytes>>>,
    retry: Option<Instant>,
    tries: u8,
}
impl Artwork {
    pub fn update(&mut self, m: &mut crate::media::Snapshot) {
        if self.id != Some(m.cover_id) {
            *self = Self {
                id: Some(m.cover_id),
                ..Default::default()
            };
        }
        let Some(data) = m.cover.clone() else { return };
        if m.source != "Яндекс Музыка" {
            return;
        }
        if let Some(rx) = &self.job {
            if let Ok(result) = rx.try_recv() {
                self.job = None;
                self.best = result;
                self.retry = Some(
                    Instant::now() + Duration::from_secs(if self.tries == 1 { 3 } else { 15 }),
                );
            }
        }
        if let Some(image) = &self.best {
            m.cover = Some(image.clone());
            m.cover_id |= 1 << 63;
        } else if self.tries < 3
            && self.job.is_none()
            && self.retry.is_none_or(|t| t <= Instant::now())
        {
            self.tries += 1;
            let (tx, rx) = mpsc::channel();
            self.job = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(better(&data));
            });
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn rejects_unrelated_images() {
        let a = vec![80; 1200];
        assert!(super::matches(&a, &vec![83; 1200]));
        assert!(!super::matches(&a, &vec![125; 1200]));
        assert!(!super::matches(&[], &[]));
    }
}
