use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const ASSET_PREFIX: &str = "bench-suite-usb-";
pub const ASSET_SUFFIX: &str = ".img.zst";

pub fn cache() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("bench-suite").join("usb")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: Option<String>,
    pub sha256_url: Option<String>,
    pub page: String,
}

pub fn pick(release: &egui_bench::update::Release) -> Option<Image> {
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.starts_with(ASSET_PREFIX) && a.name.ends_with(ASSET_SUFFIX))?;
    let sums = release.asset(&format!("{}.sha256", asset.name));
    Some(Image {
        tag: release.tag.clone(),
        name: asset.name.clone(),
        url: asset.url.clone(),
        bytes: asset.bytes,
        sha256: asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).map(str::to_string),
        sha256_url: sums.map(|a| a.url.clone()),
        page: release.page.clone(),
    })
}

pub fn parse_sum(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut w = l.split_whitespace();
        let sum = w.next()?;
        let file = w.next().map(|f| f.trim_start_matches('*'));
        let ok = sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit());
        (ok && file.is_none_or(|f| f == name)).then(|| sum.to_ascii_lowercase())
    })
}

pub fn unpacked_size(file: &Path) -> Option<u64> {
    let mut head = [0u8; 32];
    let n = File::open(file).ok()?.read(&mut head).ok()?;
    zstd::zstd_safe::get_frame_content_size(&head[..n]).ok().flatten()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .user_agent("bench-suite")
        .build()
        .new_agent()
}

pub fn part_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.part"))
}

pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub struct Job<'a> {
    pub url: &'a str,
    pub dir: &'a Path,
    pub name: &'a str,
    pub bytes: u64,
    pub sha256: &'a str,
}

pub fn download(
    job: &Job,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let Job { url, dir, name, bytes, sha256 } = *job;
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let done = dir.join(name);
    if done.is_file() && hash_file(&done).is_ok_and(|h| h.eq_ignore_ascii_case(sha256)) {
        progress(bytes, bytes);
        return Ok(done);
    }
    let part = part_path(dir, name);
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if bytes > 0 && have > bytes {
        let _ = fs::remove_file(&part);
        have = 0;
    }
    if bytes == 0 || have < bytes {
        let mut req = agent().get(url);
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let res = req.call().map_err(|e| format!("{name}: {e}"))?;
        let status = res.status().as_u16();
        let mut file = match status {
            206 => OpenOptions::new().append(true).open(&part),
            200 => {
                have = 0;
                File::create(&part)
            }
            s => return Err(format!("{name}: the server answered {s}")),
        }
        .map_err(|e| format!("{}: {e}", part.display()))?;
        let mut reader = res.into_body().into_with_config().limit(u64::MAX).reader();
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = have;
        let mut broken = None;
        loop {
            if cancelled() {
                return Err("download stopped, it continues from here next time".into());
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    got += n as u64;
                    progress(got, bytes);
                }
                Err(e) => {
                    broken = Some(e.to_string());
                    break;
                }
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        if let Some(e) = broken {
            return Err(format!("{name}: {e}. Start again to continue from here"));
        }
    }
    let got = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if bytes > 0 && got < bytes {
        return Err(format!(
            "{name}: {got} bytes arrived of {bytes}. Start again to continue from here"
        ));
    }
    let have = hash_file(&part).map_err(|e| e.to_string())?;
    if !have.eq_ignore_ascii_case(sha256) {
        let _ = fs::remove_file(&part);
        return Err(format!("{name} does not match its published sha256, it was deleted"));
    }
    fs::rename(&part, &done).map_err(|e| e.to_string())?;
    Ok(done)
}

pub fn expected_sum(image: &Image) -> Result<String, String> {
    if let Some(url) = &image.sha256_url {
        let text = egui_bench::update::fetch_text(url, 4096)?;
        return parse_sum(&text, &image.name)
            .ok_or_else(|| format!("{url} has no sha256 for {}", image.name));
    }
    image.sha256.clone().ok_or_else(|| format!("{} has no published sha256", image.name))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    pub fn serve(body: Vec<u8>, drop_first_after: Option<usize>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut first = true;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut from = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                    if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        from = r.trim().trim_end_matches('-').parse().unwrap();
                    }
                }
                let slice = &body[from..];
                let head = if from > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\nConnection: close\r\n\r\n",
                        slice.len(),
                        body.len() - 1,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        slice.len()
                    )
                };
                let _ = stream.write_all(head.as_bytes());
                if let (true, Some(cut)) = (first, drop_first_after) {
                    let _ = stream.write_all(&slice[..cut]);
                } else {
                    let _ = stream.write_all(slice);
                }
                first = false;
            }
        });
        format!("http://127.0.0.1:{port}/img.zst")
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bench-fetch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn body() -> Vec<u8> {
        (0..300_000u32).map(|i| (i % 251) as u8).collect()
    }

    fn sum(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    fn run(url: &str, dir: &Path, data: &[u8], sha: &str) -> Result<PathBuf, String> {
        let job = Job { url, dir, name: "a.img.zst", bytes: data.len() as u64, sha256: sha };
        download(&job, &|| false, &mut |_, _| {})
    }

    #[test]
    fn a_truncated_download_resumes_and_passes_the_hash() {
        let data = body();
        let url = serve(data.clone(), Some(100_000));
        let dir = scratch("resume");
        let first = run(&url, &dir, &data, &sum(&data));
        assert!(first.is_err(), "{first:?}");
        let kept = fs::metadata(part_path(&dir, "a.img.zst")).unwrap().len();
        assert!(kept > 0 && kept < data.len() as u64, "{kept}");
        let got = run(&url, &dir, &data, &sum(&data)).unwrap();
        assert_eq!(fs::read(got).unwrap(), data);
        assert!(!part_path(&dir, "a.img.zst").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_bad_hash_is_refused_and_the_file_is_deleted() {
        let data = body();
        let url = serve(data.clone(), None);
        let dir = scratch("badhash");
        let err = run(&url, &dir, &data, &sum(b"something else")).unwrap_err();
        assert!(err.contains("does not match its published sha256"), "{err}");
        assert!(!dir.join("a.img.zst").exists());
        assert!(!part_path(&dir, "a.img.zst").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_finished_download_in_the_cache_is_reused_without_the_network() {
        let data = body();
        let dir = scratch("reuse");
        fs::write(dir.join("a.img.zst"), &data).unwrap();
        let got = run("http://127.0.0.1:1/never", &dir, &data, &sum(&data)).unwrap();
        assert_eq!(got, dir.join("a.img.zst"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_sha256_file_is_read_by_name_and_the_asset_is_picked_from_a_release() {
        let line = format!("{}  bench-suite-usb-v1.img.zst\n", "ab".repeat(32));
        assert_eq!(parse_sum(&line, "bench-suite-usb-v1.img.zst"), Some("ab".repeat(32)));
        assert_eq!(parse_sum(&line, "other.zst"), None);
        let release = egui_bench::update::parse(
            r#"{"tag_name":"v1.2.3","html_url":"https://example/r","published_at":"x","assets":[
            {"name":"bench-suite-usb-v1.2.3.img.zst","browser_download_url":"https://example/i","size":1234},
            {"name":"bench-suite-usb-v1.2.3.img.zst.sha256","browser_download_url":"https://example/s","size":90},
            {"name":"bench-suite-linux.tar.gz","browser_download_url":"https://example/t","size":5}]}"#,
        )
        .unwrap();
        let image = pick(&release).unwrap();
        assert_eq!(image.bytes, 1234);
        assert_eq!(image.sha256_url.as_deref(), Some("https://example/s"));
        assert_eq!(image.tag, "v1.2.3");
    }

    #[test]
    fn the_unpacked_size_comes_from_the_zstd_header() {
        let dir = scratch("zstd");
        let raw = vec![7u8; 123_456];
        let mut enc = zstd::Encoder::new(Vec::new(), 3).unwrap();
        enc.set_pledged_src_size(Some(raw.len() as u64)).unwrap();
        enc.write_all(&raw).unwrap();
        fs::write(dir.join("sized.zst"), enc.finish().unwrap()).unwrap();
        assert_eq!(unpacked_size(&dir.join("sized.zst")), Some(123_456));
        fs::remove_dir_all(dir).unwrap();
    }
}
