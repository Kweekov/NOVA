//! Site icons are fetched outside the privileged WebView. Never send saved paths,
//! query strings or credentials, and never run scripts from the fetched page.
use scraper::{Html, Selector};
use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Cursor, Read},
    sync::mpsc,
    thread,
    time::Duration,
};
use url::Url;

fn root(input: &str) -> Option<Url> {
    let u = Url::parse(input).ok()?;
    if !matches!(u.scheme(), "https" | "http") || !u.username().is_empty() || u.password().is_some()
    {
        return None;
    }
    Url::parse(&u.origin().ascii_serialization()).ok()
}
fn candidates(base: &Url, page: &str) -> Vec<Url> {
    let doc = Html::parse_document(page);
    let links = Selector::parse("link[rel][href]").unwrap();
    let mut list = Vec::new();
    for el in doc.select(&links) {
        let e = el.value();
        if !e
            .attr("rel")
            .unwrap_or("")
            .split_ascii_whitespace()
            .any(|rel| {
                matches!(
                    rel.to_ascii_lowercase().as_str(),
                    "icon" | "apple-touch-icon" | "apple-touch-icon-precomposed"
                )
            })
        {
            continue;
        }
        let Ok(url) = base.join(e.attr("href").unwrap_or("")) else {
            continue;
        };
        if url.origin() != base.origin()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.path().to_ascii_lowercase().ends_with(".svg")
        {
            continue;
        }
        let size = e
            .attr("sizes")
            .and_then(|v| v.split('x').next()?.parse::<u32>().ok())
            .unwrap_or(32);
        list.push((size.abs_diff(64), url))
    }
    list.sort_by_key(|e| e.0);
    let mut result = Vec::new();
    for url in list
        .into_iter()
        .map(|(_, u)| u)
        .chain(base.join("/favicon.ico"))
    {
        if !result.contains(&url) {
            result.push(url)
        }
        if result.len() == 3 {
            break;
        }
    }
    let fallback = base.join("/favicon.ico").unwrap();
    if !result.contains(&fallback) {
        result.push(fallback)
    }
    result
}
fn decode(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    let icon = reader.decode().ok()?.thumbnail(64, 64);
    let mut png = Cursor::new(Vec::new());
    icon.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}
fn fetch(base: &Url) -> Option<Vec<u8>> {
    let mut hash = DefaultHasher::new();
    base.as_str().hash(&mut hash);
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("NOVA")
        .join("favicons");
    let path = dir.join(format!("{:016x}.png", hash.finish()));
    let old = fs::read(&path).ok().and_then(decode);
    if old.is_some()
        && fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|age| age.as_secs() < 7 * 86400)
    {
        return old;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(4)))
        .build()
        .into();
    let get = |url: &Url, limit| -> Option<Vec<u8>> {
        let mut r = agent.get(url.as_str()).call().ok()?;
        if !r.status().is_success() {
            return None;
        }
        let mut bytes = Vec::new();
        r.body_mut()
            .as_reader()
            .take(limit)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(bytes)
    };
    let head = get(base, 196608).unwrap_or_default();
    for url in candidates(base, &String::from_utf8_lossy(&head)) {
        if let Some(icon) = get(&url, 1048576).and_then(decode) {
            let _ = fs::create_dir_all(&dir);
            let _ = fs::write(&path, &icon);
            return Some(icon);
        }
    }
    old
}
pub struct Cache {
    entries: HashMap<Url, Option<String>>,
    jobs: mpsc::Sender<Url>,
    results: mpsc::Receiver<(Url, Vec<u8>)>,
}
impl Default for Cache {
    fn default() -> Self {
        let (jobs, rx) = mpsc::channel::<Url>();
        let (tx, results) = mpsc::channel();
        thread::spawn(move || {
            while let Ok(url) = rx.recv() {
                if let Some(data) = fetch(&url) {
                    if tx.send((url, data)).is_err() {
                        break;
                    }
                }
            }
        });
        Self {
            entries: HashMap::new(),
            jobs,
            results,
        }
    }
}
impl Cache {
    pub fn request(&mut self, site: &str) {
        if let Some(url) = root(site) {
            if !self.entries.contains_key(&url) {
                self.entries.insert(url.clone(), None);
                let _ = self.jobs.send(url);
            }
        }
    }
    pub fn get(&self, site: &str) -> Option<&String> {
        self.entries.get(&root(site)?)?.as_ref()
    }
    pub fn poll(&mut self, encode: fn(&[u8]) -> String) -> bool {
        let mut changed = false;
        while let Ok((url, icon)) = self.results.try_recv() {
            self.entries.insert(url, Some(encode(&icon)));
            changed = true;
        }
        changed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn origin_only_and_local_links() {
        let base = root("https://example.org/a/?q=test#title").unwrap();
        assert_eq!(base.as_str(), "https://example.org/");
        assert!(root("file:///C:/test").is_none());
        assert!(root("http://user:pass@example.org/").is_none());
        let links = candidates(
            &base,
            r#"<link href='//other.org/icon.png' rel='icon'><link href='a.ico' rel='shortcut ICON'><link rel="apple-touch-icon" sizes="64x64" href="/big.png">"#,
        );
        assert_eq!(
            links.iter().map(Url::path).collect::<Vec<_>>(),
            ["/big.png", "/a.ico", "/favicon.ico"]
        );
        assert!(decode(b"not an icon".to_vec()).is_none());
        assert!(
            decode(include_bytes!("../assets/nova.ico").to_vec())
                .unwrap()
                .starts_with(b"\x89PNG")
        );
    }
}
