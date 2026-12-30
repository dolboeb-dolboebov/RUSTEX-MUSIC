use std::{
    fmt::Write as _,
    fs::{self, File},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

use eframe::egui;
use sha2::{Digest, Sha256};
use windows_registry::CURRENT_USER;

const MAX_COVER_BYTES: usize = 512 * 1024;
const MAX_CACHE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_CACHE_FILES: usize = 400;

#[derive(Clone)]
pub struct CoverCache(PathBuf);

impl CoverCache {
    pub fn from_settings() -> Option<Self> {
        let configured = CURRENT_USER
            .open(r"Software\Rustik")
            .and_then(|key| key.get_string("CacheDirectory"))
            .ok()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        let root = configured.or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .map(|path| path.join("Rustik").join("Cache"))
        })?;
        Some(Self(root.join("RustikCovers")))
    }

    fn path_for(&self, url: &str) -> PathBuf {
        let mut name = String::with_capacity(70);
        for byte in &Sha256::digest(url.as_bytes()) {
            let _ = write!(name, "{byte:02x}");
        }
        name.push_str(".cover");
        self.0.join(name)
    }

    fn prune(&self) -> std::io::Result<()> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.0)?.flatten() {
            let path = entry.path();
            if !is_cover_file(&path) || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            if let Ok(metadata) = entry.metadata() {
                files.push((metadata.modified().ok(), metadata.len(), path));
            }
        }

        let mut bytes: u64 = files.iter().map(|(_, size, _)| size).sum();
        let mut count = files.len();
        files.sort_unstable_by_key(|(modified, _, _)| *modified);
        for (_, size, path) in files {
            if count <= MAX_CACHE_FILES && bytes <= MAX_CACHE_BYTES {
                break;
            }
            if fs::remove_file(path).is_ok() {
                count -= 1;
                bytes -= size;
            }
        }
        Ok(())
    }
}

fn is_cover_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "cover")
        && path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| {
                stem.len() == 64 && stem.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
}

pub async fn fetch_cover(
    client: &reqwest::Client,
    cache: Option<CoverCache>,
    url: &str,
) -> Option<egui::ColorImage> {
    let path = cache.as_ref().map(|cache| cache.path_for(url));
    if let Some(path) = path.clone()
        && let Ok(Some(image)) = tokio::task::spawn_blocking(move || read_cover(&path)).await
    {
        return Some(image);
    }

    let mut response = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if data.len() + chunk.len() > MAX_COVER_BYTES {
            return None;
        }
        data.extend_from_slice(&chunk);
    }

    tokio::task::spawn_blocking(move || {
        let image = decode_cover(&data)?;
        if let Some((cache, path)) = cache.zip(path) {
            let _ = write_cover(&cache, &path, &data);
        }
        Some(image)
    })
    .await
    .ok()?
}

fn read_cover(path: &Path) -> Option<egui::ColorImage> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take((MAX_COVER_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_COVER_BYTES {
        return None;
    }
    decode_cover(&bytes)
}

fn write_cover(cache: &CoverCache, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(&cache.0)?;
    let mut file = tempfile::NamedTempFile::new_in(&cache.0)?;
    file.write_all(bytes)?;
    file.persist(path)?;
    cache.prune()
}

fn decode_cover(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(512);
    limits.max_image_height = Some(512);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        image.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_a_cover_in_the_selected_cache_without_network_access() {
        let folder = tempfile::tempdir().unwrap();
        let cache = CoverCache(folder.path().join("RustikCovers"));
        let url = "https://avatars.yandex.net/get-music/test";
        let fixture = image::DynamicImage::new_rgba8(2, 3);
        let mut bytes = Cursor::new(Vec::new());
        fixture
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        write_cover(&cache, &cache.path_for(url), bytes.get_ref()).unwrap();

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
            .build()
            .unwrap();
        let loaded = runtime
            .block_on(fetch_cover(&client, Some(cache), url))
            .unwrap();
        assert_eq!(loaded.size, [2, 3]);
    }

    #[test]
    fn prunes_only_managed_cover_files() {
        let folder = tempfile::tempdir().unwrap();
        let cache = CoverCache(folder.path().to_owned());
        let unrelated = folder.path().join("keep.txt");
        fs::write(&unrelated, b"preserve").unwrap();
        for index in 0..MAX_CACHE_FILES + 1 {
            fs::write(cache.path_for(&index.to_string()), []).unwrap();
        }
        cache.prune().unwrap();
        assert_eq!(
            fs::read_dir(folder.path()).unwrap().count(),
            MAX_CACHE_FILES + 1
        );
        assert!(unrelated.is_file());
    }
}
