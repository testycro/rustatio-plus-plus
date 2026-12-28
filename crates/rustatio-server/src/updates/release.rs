//! Releases of the project: how this server was installed, which release is newer, and the
//! archive of the standalone binary.

use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use utoipa::ToSchema;

/// Latest release of the project (GitHub API).
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/testycro/rustatio-plus-plus/releases/latest";

/// Largest archive or binary accepted.
pub const MAX_DOWNLOAD_BYTES: usize = 128 * 1024 * 1024;

/// Version of this build.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// How this server runs, which decides whether it can replace itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Deployment {
    /// In a container: updated by pulling the new image.
    Docker,
    /// The static Linux binary of the releases: can replace itself.
    Standalone,
    /// Any other build (compiled by hand, another system): updated by hand.
    Manual,
}

impl Deployment {
    pub fn current() -> Self {
        Self::detect(
            std::env::var_os("RUSTATIO_CONTAINER").is_some()
                || Path::new("/.dockerenv").exists()
                || Path::new("/run/.containerenv").exists(),
            cfg!(all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64"),
                target_env = "musl"
            )),
        )
    }

    pub const fn detect(container: bool, release_binary: bool) -> Self {
        if container {
            Self::Docker
        } else if release_binary {
            Self::Standalone
        } else {
            Self::Manual
        }
    }
}

/// True for the versions the release workflow writes: builds from the sources keep the
/// placeholder version of the workspace and never update themselves.
pub fn stamped(version: &str) -> bool {
    version != "0.1.0" && Version::parse(version).is_ok_and(|v| v.pre.is_empty())
}

/// Public key the archives of the releases are signed with: the minisign key the desktop app
/// checks its own updates with (`plugins.updater.pubkey` of its `tauri.conf.json`), in the same
/// form (base64 of the key file).
pub const RELEASE_PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDExQzQxRTM3NjlEMDkxMTYKUldRV2tkQnBOeDdFRWNrKzVPVVJ6a3pBSjZmdVVsQTVMQ21SOTY2aW0rTU9GcmpjNDdnMnMwMmEK";

/// Name of the archive of the standalone binary for this processor.
pub fn asset_name(arch: &str) -> String {
    format!("rustatio-server-{arch}-unknown-linux-musl.tar.gz")
}

#[derive(Debug, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
pub struct GithubAsset {
    pub name: String,
    pub browser_download_url: String,
    /// `sha256:<hex>`, given by GitHub for recent uploads
    #[serde(default)]
    pub digest: Option<String>,
}

/// A release newer than this server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes_url: String,
    /// Archive of the standalone binary for this processor, when the release has one
    pub archive: Option<Archive>,
    /// `SHA256SUMS` of the release, to check the archive when GitHub gives no digest
    pub checksums_url: Option<String>,
}

/// The archive of the binary, with its signature: a release without one is only reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    pub name: String,
    pub url: String,
    pub sha256: Option<String>,
    /// Its minisign signature, as the Tauri signer writes it (`<archive>.sig`)
    pub signature_url: String,
}

fn sha256_hex(value: &str) -> Option<String> {
    let hex = value.strip_prefix("sha256:").unwrap_or(value).trim();
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// The release, when it is a stable version newer than `current`.
pub fn newer_release(release: &GithubRelease, current: &str, arch: &str) -> Option<Release> {
    let version = release.tag_name.strip_prefix('v').unwrap_or(&release.tag_name);
    let latest = Version::parse(version).ok().filter(|v| v.pre.is_empty())?;
    let installed = Version::parse(current).ok()?;
    if latest.cmp_precedence(&installed).is_le() {
        return None;
    }

    let name = asset_name(arch);
    let signature = format!("{name}.sig");
    let signature_url = release
        .assets
        .iter()
        .find(|asset| asset.name == signature)
        .map(|asset| &asset.browser_download_url);
    let archive = release.assets.iter().find(|asset| asset.name == name).zip(signature_url).map(
        |(asset, signature_url)| Archive {
            name: asset.name.clone(),
            url: asset.browser_download_url.clone(),
            sha256: asset.digest.as_deref().and_then(sha256_hex),
            signature_url: signature_url.clone(),
        },
    );
    let checksums_url = release
        .assets
        .iter()
        .find(|asset| asset.name == "SHA256SUMS")
        .map(|asset| asset.browser_download_url.clone());
    let notes_url = if release.html_url.starts_with("https://") {
        release.html_url.clone()
    } else {
        format!("https://github.com/testycro/rustatio-plus-plus/releases/tag/{}", release.tag_name)
    };

    Some(Release { version: version.to_string(), notes_url, archive, checksums_url })
}

/// The checksum of `name` in a `SHA256SUMS` file (`<hex>  <name>` lines).
pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hex, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sha256_hex(hex)).flatten()
    })
}

/// Checks the archive against its expected SHA-256.
pub fn verify_sha256(bytes: &[u8], expected: &str) -> Result<(), String> {
    let actual = hex::encode(Sha256::digest(bytes));
    if actual == expected {
        Ok(())
    } else {
        Err(format!("The archive does not match its checksum (expected {expected}, got {actual})"))
    }
}

/// Checks that `signature` (a `.sig` file of the Tauri signer: base64 of a minisign signature)
/// signs `bytes` with `public_key` (base64 of a minisign public key file).
pub fn verify_signature(bytes: &[u8], signature: &[u8], public_key: &str) -> Result<(), String> {
    use base64::Engine;
    let decode = |text: &[u8]| {
        base64::engine::general_purpose::STANDARD
            .decode(text.trim_ascii())
            .ok()
            .and_then(|decoded| String::from_utf8(decoded).ok())
    };
    let key = decode(public_key.as_bytes())
        .and_then(|text| minisign_verify::PublicKey::decode(&text).ok())
        .ok_or_else(|| "The public key of the releases cannot be read".to_string())?;
    let signature = decode(signature)
        .and_then(|text| minisign_verify::Signature::decode(&text).ok())
        .ok_or_else(|| "The signature of the archive cannot be read".to_string())?;
    key.verify(bytes, &signature, true).map_err(|_| {
        "The archive is not signed with the key of the releases: it was not installed".to_string()
    })
}

/// The `rustatio-server` executable inside the release archive.
pub fn extract_binary(archive: &[u8]) -> Result<Vec<u8>, String> {
    let decoder = flate2::read::GzDecoder::new(archive);
    let mut tar = tar::Archive::new(decoder);
    let entries = tar.entries().map_err(|e| format!("Unreadable archive: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Unreadable archive: {e}"))?;
        let is_binary = entry.header().entry_type().is_file()
            && entry.path().is_ok_and(|path| path.file_name() == Some("rustatio-server".as_ref()));
        if !is_binary {
            continue;
        }
        let mut binary = Vec::new();
        entry
            .take(MAX_DOWNLOAD_BYTES as u64 + 1)
            .read_to_end(&mut binary)
            .map_err(|e| format!("Unreadable archive: {e}"))?;
        if binary.len() > MAX_DOWNLOAD_BYTES {
            return Err("The binary in the archive is too large".to_string());
        }
        return Ok(binary);
    }
    Err("The archive has no rustatio-server binary".to_string())
}
