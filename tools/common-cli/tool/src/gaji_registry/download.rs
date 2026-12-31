use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use zip::ZipArchive;

use super::query::select_entry;
use super::{build_diag, build_read_guard, load_entries_with_guard, sha256_hex_prefixed, ReadGuardOptions};

#[derive(Clone, Debug, Default)]
pub struct DownloadOptions {
    pub include_yanked: bool,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub allow_http: bool,
    pub vendor_out: Option<PathBuf>,
}

pub fn run_download(
    index_path: &Path,
    scope: &str,
    name: &str,
    version: &str,
    out: &Path,
    include_yanked: bool,
) -> Result<(), String> {
    run_download_with_options(
        index_path,
        scope,
        name,
        version,
        out,
        &ReadGuardOptions::default(),
        &DownloadOptions {
            include_yanked,
            ..DownloadOptions::default()
        },
    )
}

pub fn run_download_with_guard(
    index_path: &Path,
    scope: &str,
    name: &str,
    version: &str,
    out: &Path,
    include_yanked: bool,
    guard: &ReadGuardOptions,
) -> Result<(), String> {
    run_download_with_options(
        index_path,
        scope,
        name,
        version,
        out,
        guard,
        &DownloadOptions {
            include_yanked,
            ..DownloadOptions::default()
        },
    )
}

pub fn run_download_with_options(
    index_path: &Path,
    scope: &str,
    name: &str,
    version: &str,
    out: &Path,
    guard: &ReadGuardOptions,
    options: &DownloadOptions,
) -> Result<(), String> {
    let entries = load_entries_with_guard(index_path, guard)?;
    let Some(entry) = select_entry(entries.as_slice(), scope, name, version) else {
        return Err(build_diag(
            "E_REG_INDEX_NOT_FOUND",
            &format!("scope={} name={} version={}", scope, name, version),
            None,
            Some("요청 version이 인덱스에 존재하는지 확인하세요.".to_string()),
        ));
    };
    if entry.yanked && !options.include_yanked {
        return Err(build_diag(
            "E_REG_YANKED_LOCKED",
            &format!("scope={} name={} version={}", scope, name, version),
            None,
            Some("--include-yanked를 명시하거나 yanked가 아닌 버전을 고르세요.".to_string()),
        ));
    }
    let Some(download_url) = entry.download_url.as_deref() else {
        return Err(build_diag(
            "E_REG_DOWNLOAD_URL_REQUIRED",
            &format!("scope={} name={} version={}", scope, name, version),
            None,
            Some("index entry에 download_url을 추가하세요.".to_string()),
        ));
    };
    let Some(expected_sha256) = entry.archive_sha256.as_deref() else {
        return Err(build_diag(
            "E_REG_ARCHIVE_SHA256_REQUIRED",
            &format!("scope={} name={} version={}", scope, name, version),
            None,
            Some("index entry에 archive_sha256을 채우세요.".to_string()),
        ));
    };
    let (bytes, source_label) =
        fetch_download_bytes(index_path, download_url, expected_sha256, options)?;
    verify_archive_sha256(scope, name, version, expected_sha256, &bytes)?;

    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            build_diag(
                "E_REG_DOWNLOAD_WRITE",
                &format!("path={} {}", out.display(), e),
                None,
                Some("download 산출물 경로를 확인하세요.".to_string()),
            )
        })?;
    }
    fs::write(out, &bytes).map_err(|e| {
        build_diag(
            "E_REG_DOWNLOAD_WRITE",
            &format!("path={} {}", out.display(), e),
            None,
            Some("download 산출물 파일 쓰기 권한/경로를 확인하세요.".to_string()),
        )
    })?;

    if let Some(vendor_out) = options.vendor_out.as_deref() {
        let package_dir = vendor_out.join(vendor_package_dir_name(name)?);
        let unpacked = unpack_package_archive_to_vendor(&bytes, &package_dir)?;
        println!("registry_download_vendor_out={}", package_dir.display());
        println!("registry_download_vendor_files={}", unpacked);
    }

    let actual_sha256 = sha256_hex_prefixed(&bytes);
    println!("registry_download_ok={}/{}@{}", scope, name, version);
    println!("registry_download_source={}", source_label);
    println!("registry_download_out={}", out.display());
    println!("registry_download_archive_sha256={}", actual_sha256);
    Ok(())
}

#[derive(Clone, Debug)]
enum DownloadSource {
    Local(PathBuf),
    Http(String),
}

fn fetch_download_bytes(
    index_path: &Path,
    download_url: &str,
    expected_sha256: &str,
    options: &DownloadOptions,
) -> Result<(Vec<u8>, String), String> {
    let cache_blob = match options.cache_dir.as_deref() {
        Some(cache_dir) => Some(cache_blob_path(cache_dir, expected_sha256)?),
        None => None,
    };

    if let Some(cache_path) = cache_blob.as_deref() {
        if cache_path.exists() {
            let bytes = fs::read(cache_path).map_err(|e| {
                build_diag(
                    "E_REG_CACHE_READ",
                    &format!("cache_path={} {}", cache_path.display(), e),
                    None,
                    Some("cache 파일 권한/경로를 확인하세요.".to_string()),
                )
            })?;
            verify_expected_archive_sha256(expected_sha256, &bytes, "cache read")?;
            return Ok((bytes, format!("cache://{}", cache_path.display())));
        }
    }

    if options.offline {
        let detail = if let Some(cache_path) = cache_blob.as_deref() {
            format!(
                "download_url={} cache_path={} (miss)",
                download_url,
                cache_path.display()
            )
        } else {
            format!("download_url={} cache_dir=(none)", download_url)
        };
        return Err(build_diag(
            "E_CACHE_UNAVAILABLE_OFFLINE",
            &detail,
            None,
            Some("offline 실행에는 --cache-dir <path>로 사전 캐시를 준비하세요.".to_string()),
        ));
    }

    let source = resolve_download_source(index_path, download_url)?;
    let (bytes, source_label) = match source {
        DownloadSource::Local(path) => {
            let bytes = fs::read(&path).map_err(|e| {
                build_diag(
                    "E_REG_DOWNLOAD_READ",
                    &format!(
                        "download_url={} path={} {}",
                        download_url,
                        path.display(),
                        e
                    ),
                    None,
                    Some("download_url 파일 경로/권한을 확인하세요.".to_string()),
                )
            })?;
            (bytes, format!("file://{}", path.display()))
        }
        DownloadSource::Http(url) => {
            if !options.allow_http {
                return Err(build_diag(
                    "E_REG_DOWNLOAD_HTTP_DISABLED",
                    &format!("download_url={}", url),
                    None,
                    Some("HTTP(S) download를 허용하려면 --allow-http를 지정하세요.".to_string()),
                ));
            }
            let bytes = fetch_http_bytes(&url)?;
            (bytes, url)
        }
    };

    verify_expected_archive_sha256(expected_sha256, &bytes, "download fetch")?;
    if let Some(cache_path) = cache_blob.as_deref() {
        write_cache_blob(cache_path, &bytes)?;
    }
    Ok((bytes, source_label))
}

fn resolve_download_source(
    index_path: &Path,
    download_url: &str,
) -> Result<DownloadSource, String> {
    if let Some(raw) = download_url.strip_prefix("file://") {
        return Ok(DownloadSource::Local(resolve_local_download_path(
            index_path,
            normalize_file_url_path(raw),
        )));
    }
    if let Some((scheme, _)) = download_url.split_once("://") {
        if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            return Ok(DownloadSource::Http(download_url.to_string()));
        }
        return Err(build_diag(
            "E_REG_DOWNLOAD_URL_SCHEME",
            &format!("download_url={}", download_url),
            None,
            Some("download_url은 file://, 로컬 경로, http(s)://만 지원합니다.".to_string()),
        ));
    }
    Ok(DownloadSource::Local(resolve_local_download_path(
        index_path,
        download_url,
    )))
}

fn resolve_local_download_path(index_path: &Path, raw: &str) -> PathBuf {
    let candidate = PathBuf::from(raw);
    if candidate.is_absolute() {
        candidate
    } else {
        index_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(candidate)
    }
}

fn fetch_http_bytes(download_url: &str) -> Result<Vec<u8>, String> {
    let response = ureq::get(download_url).call().map_err(|e| {
        build_diag(
            "E_REG_DOWNLOAD_HTTP_FAILED",
            &format!("download_url={} {}", download_url, e),
            None,
            Some("HTTP endpoint/네트워크 상태를 확인하세요.".to_string()),
        )
    })?;
    let mut reader = response.into_reader();
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(|e| {
        build_diag(
            "E_REG_DOWNLOAD_HTTP_FAILED",
            &format!("download_url={} {}", download_url, e),
            None,
            Some("HTTP response read 실패 원인을 확인하세요.".to_string()),
        )
    })?;
    Ok(bytes)
}

fn write_cache_blob(cache_path: &Path, bytes: &[u8]) -> Result<(), String> {
    if cache_path.exists() {
        return Ok(());
    }
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            build_diag(
                "E_REG_CACHE_WRITE",
                &format!("cache_path={} {}", cache_path.display(), e),
                None,
                Some("cache 디렉터리 생성 권한/경로를 확인하세요.".to_string()),
            )
        })?;
    }
    fs::write(cache_path, bytes).map_err(|e| {
        build_diag(
            "E_REG_CACHE_WRITE",
            &format!("cache_path={} {}", cache_path.display(), e),
            None,
            Some("cache 파일 쓰기 권한/디스크 공간을 확인하세요.".to_string()),
        )
    })
}

fn cache_blob_path(cache_dir: &Path, expected_sha256: &str) -> Result<PathBuf, String> {
    let Some(hex) = expected_sha256.strip_prefix("sha256:") else {
        return Err(build_diag(
            "E_REG_ARCHIVE_SHA256_INVALID",
            &format!("archive_sha256={}", expected_sha256),
            None,
            Some("archive_sha256 형식을 sha256:<64hex>로 맞추세요.".to_string()),
        ));
    };
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(build_diag(
            "E_REG_ARCHIVE_SHA256_INVALID",
            &format!("archive_sha256={}", expected_sha256),
            None,
            Some("archive_sha256 형식을 sha256:<64hex>로 맞추세요.".to_string()),
        ));
    }
    Ok(cache_dir
        .join("blobs")
        .join("sha256")
        .join(hex.to_ascii_lowercase()))
}

fn verify_expected_archive_sha256(
    expected_sha256: &str,
    bytes: &[u8],
    source: &str,
) -> Result<(), String> {
    let actual_sha256 = sha256_hex_prefixed(bytes);
    if actual_sha256 != expected_sha256 {
        return Err(build_diag(
            "E_REG_ARCHIVE_SHA256_MISMATCH",
            &format!(
                "expected={} actual={} source={}",
                expected_sha256, actual_sha256, source
            ),
            None,
            Some("registry index의 archive_sha256 또는 archive 내용을 다시 맞추세요.".to_string()),
        ));
    }
    Ok(())
}

fn normalize_file_url_path(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[2] == b':' {
        &raw[1..]
    } else {
        raw
    }
}

fn verify_archive_sha256(
    scope: &str,
    name: &str,
    version: &str,
    expected_sha256: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let actual_sha256 = sha256_hex_prefixed(bytes);
    if actual_sha256 != expected_sha256 {
        return Err(build_diag(
            "E_REG_ARCHIVE_SHA256_MISMATCH",
            &format!(
                "scope={} name={} version={} expected={} actual={}",
                scope, name, version, expected_sha256, actual_sha256
            ),
            None,
            Some("registry index의 archive_sha256 또는 archive 내용을 다시 맞추세요.".to_string()),
        ));
    }
    Ok(())
}

fn vendor_package_dir_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
    {
        return Err(build_diag(
            "E_REG_DOWNLOAD_VENDOR_NAME",
            &format!("name={}", name),
            None,
            Some(
                "registry package name은 vendor/gaji 하위 단일 디렉터리 이름이어야 합니다."
                    .to_string(),
            ),
        ));
    }
    Ok(trimmed.to_string())
}

fn unpack_package_archive_to_vendor(bytes: &[u8], package_dir: &Path) -> Result<usize, String> {
    if package_dir.exists() {
        fs::remove_dir_all(package_dir).map_err(|e| {
            build_diag(
                "E_REG_DOWNLOAD_VENDOR_WRITE",
                &format!("path={} {}", package_dir.display(), e),
                None,
                Some("기존 vendor package 디렉터리 삭제 권한을 확인하세요.".to_string()),
            )
        })?;
    }
    fs::create_dir_all(package_dir).map_err(|e| {
        build_diag(
            "E_REG_DOWNLOAD_VENDOR_WRITE",
            &format!("path={} {}", package_dir.display(), e),
            None,
            Some("vendor package 디렉터리 생성 권한/경로를 확인하세요.".to_string()),
        )
    })?;

    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| {
        build_diag(
            "E_REG_DOWNLOAD_UNPACK",
            &format!("zip open failed: {}", e),
            None,
            Some("registry archive가 publish 산출 zip인지 확인하세요.".to_string()),
        )
    })?;
    let mut file_count = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| {
            build_diag(
                "E_REG_DOWNLOAD_UNPACK",
                &format!("zip entry failed: {}", e),
                None,
                Some("registry archive entry를 확인하세요.".to_string()),
            )
        })?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        validate_download_archive_entry_path(&name)?;
        let out_path = package_dir.join(Path::new(&name));
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                build_diag(
                    "E_REG_DOWNLOAD_VENDOR_WRITE",
                    &format!("path={} {}", parent.display(), e),
                    None,
                    Some("vendor 하위 디렉터리 생성 권한/경로를 확인하세요.".to_string()),
                )
            })?;
        }
        let mut out_file = fs::File::create(&out_path).map_err(|e| {
            build_diag(
                "E_REG_DOWNLOAD_VENDOR_WRITE",
                &format!("path={} {}", out_path.display(), e),
                None,
                Some("vendor 파일 쓰기 권한/경로를 확인하세요.".to_string()),
            )
        })?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| {
            build_diag(
                "E_REG_DOWNLOAD_VENDOR_WRITE",
                &format!("path={} {}", out_path.display(), e),
                None,
                Some("vendor 파일 쓰기 중 I/O 오류를 확인하세요.".to_string()),
            )
        })?;
        file_count += 1;
    }
    if !package_dir.join("gaji.toml").is_file() {
        return Err(build_diag(
            "E_REG_DOWNLOAD_VENDOR_META",
            &format!("path={} missing gaji.toml", package_dir.display()),
            None,
            Some("registry archive가 gaji package 루트 파일을 포함하는지 확인하세요.".to_string()),
        ));
    }
    Ok(file_count)
}

fn validate_download_archive_entry_path(path: &str) -> Result<(), String> {
    if path.trim().is_empty() || path.contains('\\') {
        return Err(build_diag(
            "E_REG_DOWNLOAD_ARCHIVE_PATH",
            &format!("entry={}", path),
            None,
            Some("archive 내부 경로는 안전한 상대 경로여야 합니다.".to_string()),
        ));
    }
    let p = Path::new(path);
    for comp in p.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) | Component::ParentDir => {
                return Err(build_diag(
                    "E_REG_DOWNLOAD_ARCHIVE_PATH",
                    &format!("entry={}", path),
                    None,
                    Some("archive 내부 경로는 vendor 밖을 가리킬 수 없습니다.".to_string()),
                ));
            }
        }
    }
    Ok(())
}

