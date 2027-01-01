//! Manual, read-only update lookup for the single official public repository.
//! No caller-provided endpoint, automatic scheduling, token, telemetry, asset
//! download, installer execution, or database access.
use crate::model::Rp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::time::Duration;

pub const RELEASE_API: &str = "https://api.github.com/repos/Harzy69/RealtyPocket/releases/latest";
const RELEASE_ORIGIN: &str = "https://github.com/Harzy69/RealtyPocket/releases";
const MAX_RESPONSE: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    /// Values: available, same, older.
    pub state: String,
    /// Canonical URL of the official GitHub release page. Only opened by the UI
    /// after a second, explicit user action; no asset URL is exposed here.
    pub release_url: String,
    pub assets: Vec<UpdateAsset>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UpdateAsset {
    pub name: String,
    /// Values: installer, zip.
    pub kind: String,
    pub size: u64,
    /// Exactly 64 lowercase hex characters, without "sha256:".
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version([u64; 3]);

impl Version {
    /// Stable SemVer core only: exactly three ASCII decimal integers,
    /// without noncanonical leading zeroes, prerelease or build metadata.
    fn parse(s: &str) -> Option<Self> {
        let mut parts = s.split('.');
        let mut result = [0; 3];
        for n in &mut result {
            let p = parts.next()?;
            if p.is_empty()
                || !p.bytes().all(|c| c.is_ascii_digit())
                || p.len() > 1 && p.starts_with('0')
            {
                return None;
            }
            *n = p.parse().ok()?;
        }
        if parts.next().is_some() {
            return None;
        }
        Some(Self(result))
    }

    fn text(self) -> String {
        format!("{}.{}.{}", self.0[0], self.0[1], self.0[2])
    }
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    html_url: String,
    assets: Vec<RawAsset>,
}

#[derive(Debug, Deserialize)]
struct RawAsset {
    name: String,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    browser_download_url: Option<String>,
}

fn valid_digest(raw: Option<&str>) -> Option<String> {
    let digest = raw?.strip_prefix("sha256:")?;
    if digest.len() != 64 || !digest.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(digest.to_ascii_lowercase())
}

/// Validate a fixed-endpoint GitHub response without performing any I/O. Both
/// release and asset URLs in metadata must be exactly the paths implied by the
/// canonical stable tag and approved Windows artifact names. All other assets
/// are ignored; a matching artifact with broken metadata fails closed.
pub fn parse(body: &str, current: &str) -> Rp<UpdateInfo> {
    if body.len() > MAX_RESPONSE {
        return Err("Ответ GitHub слишком большой.".into());
    }
    let installed = Version::parse(current).ok_or("Некорректная собственная версия программы.")?;
    let release: Release = serde_json::from_str(body)
        .map_err(|_| "Некорректный ответ GitHub Releases.".to_string())?;
    if release.draft || release.prerelease {
        return Err(
            "GitHub вернул черновик или предварительный релиз. Проверка остановлена.".into(),
        );
    }
    let latest = release
        .tag_name
        .strip_prefix('v')
        .and_then(Version::parse)
        .ok_or("Ожидался тег стабильной версии vX.Y.Z.")?;
    let latest_version = latest.text();
    let tag = format!("v{latest_version}");
    let release_url = format!("{RELEASE_ORIGIN}/tag/{tag}");
    if release.tag_name != tag || release.html_url != release_url {
        return Err("Получена неожиданная ссылка релиза. Проверка остановлена.".into());
    }
    let zip = format!("RealtyPocket-{latest_version}-Windows-x64.zip");
    let installer = format!("RealtyPocket-{latest_version}-Setup-x64.exe");
    let mut assets = Vec::new();
    let mut seen = BTreeSet::new();
    for asset in release.assets {
        let kind = if asset.name == installer {
            "installer"
        } else if asset.name == zip {
            "zip"
        } else {
            // Do not display or follow arbitrary asset names.
            continue;
        };
        if !seen.insert(asset.name.clone()) {
            return Err("В релизе найден повторяющийся файл Windows.".into());
        }
        let expected_url = format!("{RELEASE_ORIGIN}/download/{tag}/{}", asset.name);
        if asset.state.as_deref() != Some("uploaded")
            || asset.browser_download_url.as_deref() != Some(expected_url.as_str())
        {
            return Err(
                "Файл Windows загружен не полностью или содержит неожиданную ссылку.".into(),
            );
        }
        let size = asset
            .size
            .filter(|n| *n > 0)
            .ok_or("У файла Windows отсутствует корректный размер.")?;
        let sha256 = valid_digest(asset.digest.as_deref())
            .ok_or("У файла Windows отсутствует корректный опубликованный SHA-256.")?;
        assets.push(UpdateAsset {
            name: asset.name,
            kind: kind.into(),
            size,
            sha256,
        });
    }
    if assets.is_empty() {
        return Err("В стабильном релизе нет подходящего проверяемого файла Windows x64.".into());
    }
    // Prefer the installer if offered; earlier releases may contain only ZIP.
    assets.sort_by_key(|a| if a.kind == "installer" { 0 } else { 1 });
    let state = match latest.cmp(&installed) {
        std::cmp::Ordering::Greater => "available",
        std::cmp::Ordering::Equal => "same",
        std::cmp::Ordering::Less => "older",
    };
    Ok(UpdateInfo {
        current_version: installed.text(),
        latest_version,
        state: state.into(),
        release_url,
        assets,
    })
}

/// The UI calls this only from the user's manual update-check command.
/// Network errors never fetch another endpoint or retry in the background.
pub fn check() -> Rp<UpdateInfo> {
    let cfg = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(10)))
        .timeout_connect(Some(Duration::from_secs(5)))
        .max_redirects(0)
        .http_status_as_error(false)
        // Do not read proxy credentials from process environment. A normal
        // VPN/network route can still carry the HTTPS connection.
        .proxy(None)
        .build();
    let agent: ureq::Agent = cfg.into();
    let mut response = agent
        .get(RELEASE_API)
        .header("User-Agent", "RealtyPocket-UpdateCheck")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|_| {
            "Не удалось связаться с GitHub по HTTPS. Проверьте подключение и повторите позже."
                .to_string()
        })?;
    let status = response.status().as_u16();
    match status {
        200 => {}
        300..=399 => {
            return Err("GitHub перенаправил запрос; проверка безопасно остановлена.".into());
        }
        403 | 429 => {
            return Err("GitHub временно ограничил запросы. Повторите проверку позже.".into());
        }
        404 => return Err("Публичный стабильный релиз GitHub не найден.".into()),
        _ => {
            return Err(format!(
                "GitHub вернул HTTP {status}. Повторите проверку позже."
            ));
        }
    }
    let content_type = response
        .headers()
        .get("Content-Type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if content_type != "application/json" && !content_type.ends_with("+json") {
        return Err("GitHub вернул неожиданный формат ответа.".into());
    }
    let raw = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE as u64)
        .read_to_vec()
        .map_err(|_| "Не удалось безопасно прочитать ответ GitHub.".to_string())?;
    let body = std::str::from_utf8(&raw)
        .map_err(|_| "Ответ GitHub не в ожидаемой кодировке UTF-8.".to_string())?;
    parse(body, env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn asset(version: &str, installer: bool) -> Value {
        let suffix = if installer {
            "Setup-x64.exe"
        } else {
            "Windows-x64.zip"
        };
        let name = format!("RealtyPocket-{version}-{suffix}");
        json!({
            "name":name,
            "state":"uploaded",
            "size":123456u64,
            "digest":format!("sha256:{}","AB".repeat(32)),
            "browser_download_url":format!("{RELEASE_ORIGIN}/download/v{version}/{name}")
        })
    }

    fn release(version: &str, installer: bool) -> Value {
        let mut assets = vec![asset(version, false)];
        if installer {
            assets.push(asset(version, true));
        }
        json!({
            "tag_name":format!("v{version}"),
            "draft":false,
            "prerelease":false,
            "html_url":format!("{RELEASE_ORIGIN}/tag/v{version}"),
            "assets":assets
        })
    }

    #[test]
    fn stable_update_comparison_and_exact_asset_metadata() {
        let data = release("10.2.0", true).to_string();
        let info = parse(&data, "9.9.9").unwrap();
        assert_eq!(info.state, "available");
        assert_eq!(info.current_version, "9.9.9");
        assert_eq!(info.latest_version, "10.2.0");
        assert_eq!(
            info.release_url,
            "https://github.com/Harzy69/RealtyPocket/releases/tag/v10.2.0"
        );
        assert_eq!(info.assets.len(), 2);
        assert_eq!(info.assets[0].kind, "installer");
        assert_eq!(info.assets[0].name, "RealtyPocket-10.2.0-Setup-x64.exe");
        assert_eq!(info.assets[1].kind, "zip");
        assert_eq!(info.assets[1].sha256, "ab".repeat(32));
        assert_eq!(info.assets[1].size, 123456);
        assert_eq!(parse(&data, "10.2.0").unwrap().state, "same");
        assert_eq!(parse(&data, "10.10.0").unwrap().state, "older");
        let older = parse(&release("9.0.0", false).to_string(), "10.0.0").unwrap();
        assert_eq!(older.assets.len(), 1);
        assert_eq!(older.state, "older");
        assert_eq!(older.assets[0].kind, "zip");
        // An arbitrary unrelated asset is not displayed.
        let mut extra = release("10.0.0", true);
        extra["assets"].as_array_mut().unwrap().push(
            json!({"name":"foreign.exe","browser_download_url":"https://evil.invalid/file.exe"}),
        );
        assert_eq!(parse(&extra.to_string(), "10.0.0").unwrap().assets.len(), 2);
    }

    #[test]
    fn rejects_nonstable_malformed_and_overflowing_tags() {
        for tag in [
            "10.0.0",
            "V10.0.0",
            "v010.0.0",
            "v10.01.0",
            "v10.0.00",
            "v10.0",
            "v10.0.0.0",
            "v10.0.0-rc.1",
            "v10.0.0+build",
            "v10.0.0 ",
            " v10.0.0",
            "v10.0.-1",
            "v18446744073709551616.0.0",
        ] {
            let mut r = release("10.0.0", false);
            r["tag_name"] = json!(tag);
            assert!(parse(&r.to_string(), "9.0.0").is_err(), "{tag}");
        }
        let mut r = release("10.0.0", false);
        r["draft"] = json!(true);
        assert!(parse(&r.to_string(), "9.0.0").is_err());
        r["draft"] = json!(false);
        r["prerelease"] = json!(true);
        assert!(parse(&r.to_string(), "9.0.0").is_err());
        assert!(parse(&release("10.0.0", false).to_string(), "9.0.0-dev").is_err());
        assert!(parse("{broken", "9.0.0").is_err());
        assert!(parse(&" ".repeat(MAX_RESPONSE + 1), "9.0.0").is_err());
        let mut r = release("10.0.0", false);
        r.as_object_mut().unwrap().remove("draft");
        assert!(parse(&r.to_string(), "9.0.0").is_err());
    }

    #[test]
    fn rejects_fake_hosts_paths_and_unverified_assets() {
        for url in [
            "https://evil.invalid/Harzy69/RealtyPocket/releases/tag/v10.0.0",
            "https://github.com.evil.invalid/Harzy69/RealtyPocket/releases/tag/v10.0.0",
            "http://github.com/Harzy69/RealtyPocket/releases/tag/v10.0.0",
            "https://github.com/Harzy69/Another/releases/tag/v10.0.0",
            "https://github.com/Harzy69/RealtyPocket/releases/tag/v10.0.0?redirect=1",
            "https://github.com/Harzy69/RealtyPocket/releases/tag/v9.0.0",
        ] {
            let mut r = release("10.0.0", false);
            r["html_url"] = json!(url);
            assert!(parse(&r.to_string(), "9.0.0").is_err(), "{url}");
        }
        for (field, val) in [
            (
                "browser_download_url",
                json!("https://evil.invalid/RealtyPocket-10.0.0-Windows-x64.zip"),
            ),
            (
                "browser_download_url",
                json!(
                    "https://github.com/Harzy69/RealtyPocket/releases/download/v9.0.0/RealtyPocket-10.0.0-Windows-x64.zip"
                ),
            ),
            ("state", json!("starter")),
            ("size", json!(0)),
            ("size", json!(-1)),
            ("digest", json!(null)),
            ("digest", json!("sha1:abcdef")),
            ("digest", json!("sha256:abcdef")),
            ("digest", json!(format!("sha256:{}", "zz".repeat(32)))),
            ("name", json!("Other-10.0.0-Windows-x64.zip")),
            ("name", json!("RealtyPocket-10.0.0-Setup.exe")),
        ] {
            let mut r = release("10.0.0", false);
            r["assets"][0][field] = val;
            assert!(parse(&r.to_string(), "9.0.0").is_err(), "{field}");
        }
        let mut r = release("10.0.0", false);
        r["assets"]
            .as_array_mut()
            .unwrap()
            .push(asset("10.0.0", false));
        assert!(parse(&r.to_string(), "9.0.0").is_err());
        r["assets"] = json!([]);
        assert!(parse(&r.to_string(), "9.0.0").is_err());
    }

    #[test]
    #[ignore = "Manual isolated read-only check of the public GitHub releases endpoint"]
    fn public_latest() {
        let info = check().expect("public GitHub release check");
        assert!(info.release_url.starts_with(RELEASE_ORIGIN));
        assert!(!info.assets.is_empty());
    }
}
