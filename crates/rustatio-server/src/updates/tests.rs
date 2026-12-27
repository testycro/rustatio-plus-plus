use super::release::{
    asset_name, checksum_for, extract_binary, newer_release, stamped, verify_sha256, Deployment,
    GithubAsset, GithubRelease,
};
use super::release::{Archive, Release};
use super::service::{InstallRefused, Phase, Setup};
use super::{UpdateMode, UpdateService};
use sha2::{Digest, Sha256};

fn github_release(tag: &str, assets: Vec<GithubAsset>) -> GithubRelease {
    GithubRelease {
        tag_name: tag.to_string(),
        html_url: format!("https://github.com/testycro/rustatio-plus-plus/releases/tag/{tag}"),
        assets,
    }
}

fn asset(name: &str, digest: Option<&str>) -> GithubAsset {
    GithubAsset {
        name: name.to_string(),
        browser_download_url: format!("https://example.com/{name}"),
        digest: digest.map(str::to_string),
    }
}

fn archive_with(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder =
        tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (name, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder.append_data(&mut header, name, *data).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

#[test]
fn only_containers_and_release_binaries_are_told_apart() {
    assert_eq!(Deployment::detect(true, true), Deployment::Docker);
    assert_eq!(Deployment::detect(false, true), Deployment::Standalone);
    assert_eq!(Deployment::detect(false, false), Deployment::Manual);
}

#[test]
fn builds_from_the_sources_never_update_themselves() {
    assert!(!stamped("0.1.0"));
    assert!(!stamped("1.2.0-rc.1"));
    assert!(!stamped("dev"));
    assert!(stamped("1.2.0"));
}

#[test]
fn only_newer_stable_releases_are_offered() {
    let digest = format!("sha256:{}", "AB".repeat(32));
    let release = github_release(
        "v1.3.0",
        vec![asset(&asset_name("x86_64"), Some(&digest)), asset("SHA256SUMS", None)],
    );
    let found = newer_release(&release, "1.2.9", "x86_64").unwrap();
    assert_eq!(found.version, "1.3.0");
    let archive = found.archive.unwrap();
    assert_eq!(archive.sha256.as_deref(), Some("ab".repeat(32).as_str()));
    assert_eq!(found.checksums_url.as_deref(), Some("https://example.com/SHA256SUMS"));

    assert!(newer_release(&release, "1.3.0", "x86_64").is_none());
    assert!(newer_release(&release, "1.10.0", "x86_64").is_none());
    assert!(newer_release(&github_release("v2.0.0-beta.1", vec![]), "1.0.0", "x86_64").is_none());
    // No archive for this processor: still worth telling, not installable
    assert!(newer_release(&release, "1.0.0", "riscv64").unwrap().archive.is_none());
}

#[test]
fn checksums_are_read_from_sha256sums() {
    let sums = format!(
        "{}  Rustatio_1.3.0_amd64.deb\n{}  rustatio-server-x86_64-unknown-linux-musl.tar.gz\n",
        "1".repeat(64),
        "2".repeat(64)
    );
    assert_eq!(checksum_for(&sums, &asset_name("x86_64")), Some("2".repeat(64)));
    assert_eq!(checksum_for(&sums, &asset_name("aarch64")), None);
}

#[test]
fn the_archive_must_match_its_checksum() {
    let bytes = b"archive";
    let good = hex::encode(Sha256::digest(bytes));
    assert!(verify_sha256(bytes, &good).is_ok());
    assert!(verify_sha256(bytes, &"0".repeat(64)).is_err());
}

#[test]
fn the_binary_is_taken_from_the_archive() {
    let archive = archive_with(&[("LICENSE", b"MIT"), ("rustatio-server", b"\x7fELF binary")]);
    assert_eq!(extract_binary(&archive).unwrap(), b"\x7fELF binary");

    let without = archive_with(&[("LICENSE", b"MIT")]);
    assert!(extract_binary(&without).is_err());
    assert!(extract_binary(b"not an archive").is_err());
}

#[tokio::test]
async fn a_server_that_cannot_replace_itself_only_notifies() {
    let dir = tempfile::tempdir().unwrap();
    let service = UpdateService::for_tests(Setup::test(Deployment::Docker, false), dir.path());

    let status = service.status().await;
    assert_eq!(status.mode, UpdateMode::Notify);
    assert!(!status.mode_chosen);
    assert_eq!(status.modes, [UpdateMode::Notify, UpdateMode::Off]);
    assert!(service.set_mode(UpdateMode::Auto).await.is_err());
    assert_eq!(service.set_mode(UpdateMode::Off).await.unwrap().mode, UpdateMode::Off);
}

#[tokio::test]
async fn the_mode_is_saved_and_asked_until_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let service = UpdateService::for_tests(Setup::test(Deployment::Standalone, true), dir.path());
    let status = service.status().await;
    assert_eq!(status.mode, UpdateMode::Ask);
    assert!(!status.mode_chosen);

    service.set_mode(UpdateMode::Auto).await.unwrap();
    let reloaded = UpdateService::for_tests(Setup::test(Deployment::Standalone, true), dir.path());
    let status = reloaded.status().await;
    assert_eq!(status.mode, UpdateMode::Auto);
    assert!(status.mode_chosen);

    // Moved into a container: the saved choice can no longer apply
    let docker = UpdateService::for_tests(Setup::test(Deployment::Docker, false), dir.path());
    assert_eq!(docker.status().await.mode, UpdateMode::Notify);
}

#[tokio::test]
async fn only_the_release_found_can_be_installed() {
    let dir = tempfile::tempdir().unwrap();
    let service = UpdateService::for_tests(Setup::test(Deployment::Standalone, true), dir.path());
    assert!(service.install("9.9.9").await.is_err());
    assert_eq!(service.status().await.phase, Phase::Idle);
}

fn found(version: &str) -> Release {
    Release {
        version: version.to_string(),
        notes_url: format!(
            "https://github.com/testycro/rustatio-plus-plus/releases/tag/v{version}"
        ),
        archive: Some(Archive {
            name: asset_name("x86_64"),
            url: "https://example.com/archive.tar.gz".to_string(),
            sha256: Some("0".repeat(64)),
        }),
        checksums_url: None,
    }
}

#[tokio::test]
async fn an_installation_is_claimed_once() {
    let dir = tempfile::tempdir().unwrap();
    let service = UpdateService::for_tests(Setup::test(Deployment::Standalone, true), dir.path());
    service.set_latest_for_tests(found("9.0.0")).await;
    assert!(service.status().await.installable);

    assert_eq!(service.begin_install("8.0.0").await.unwrap_err(), InstallRefused::OtherVersion);
    assert!(service.begin_install("9.0.0").await.is_ok());
    let status = service.status().await;
    assert_eq!(status.phase, Phase::Downloading);
    assert!(!status.installable);
    // A double click, or the automatic installation, finds it in progress
    assert_eq!(service.begin_install("9.0.0").await.unwrap_err(), InstallRefused::Busy);
}

#[tokio::test]
async fn a_release_without_archive_is_not_installable() {
    let dir = tempfile::tempdir().unwrap();
    let service = UpdateService::for_tests(Setup::test(Deployment::Standalone, true), dir.path());
    let mut release = found("9.0.0");
    release.archive = None;
    service.set_latest_for_tests(release).await;

    let status = service.status().await;
    assert_eq!(status.latest.as_deref(), Some("9.0.0"));
    assert!(!status.installable);
    assert_eq!(service.begin_install("9.0.0").await.unwrap_err(), InstallRefused::OtherVersion);
}

#[tokio::test]
async fn a_docker_server_never_installs() {
    let dir = tempfile::tempdir().unwrap();
    let service = UpdateService::for_tests(Setup::test(Deployment::Docker, false), dir.path());
    service.set_latest_for_tests(found("9.0.0")).await;
    assert!(!service.status().await.installable);
    assert_eq!(service.begin_install("9.0.0").await.unwrap_err(), InstallRefused::Unsupported);
}

/// Answers every request with `body` (a latest release in the GitHub format).
async fn release_server(body: String) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request).await;
            let answer = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    format!("http://{address}/latest")
}

fn release_json(tag: &str) -> String {
    serde_json::json!({
        "tag_name": tag,
        "html_url": format!("https://github.com/testycro/rustatio-plus-plus/releases/tag/{tag}"),
        "assets": [{
            "name": asset_name(std::env::consts::ARCH),
            "browser_download_url": "https://example.com/archive.tar.gz",
            "digest": format!("sha256:{}", "a".repeat(64))
        }]
    })
    .to_string()
}

#[tokio::test]
async fn a_check_finds_the_release() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = Setup::test(Deployment::Standalone, true);
    setup.releases_api = Some(release_server(release_json("v99.0.0")).await);
    let service = UpdateService::for_tests(setup, dir.path());

    assert_eq!(service.check_for_tests().await.unwrap().as_deref(), Some("99.0.0"));
    let status = service.status().await;
    assert_eq!(status.latest.as_deref(), Some("99.0.0"));
    assert!(status.installable);
    assert!(status.checked_at.is_some());
}

#[tokio::test]
async fn a_check_never_disturbs_an_installation() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = Setup::test(Deployment::Standalone, true);
    setup.releases_api = Some(release_server(release_json("v99.1.0")).await);
    let service = UpdateService::for_tests(setup, dir.path());
    service.set_latest_for_tests(found("99.0.0")).await;
    service.begin_install("99.0.0").await.unwrap();

    // The 12-hour check finds a newer release while 99.0.0 downloads
    service.check_for_tests().await.unwrap();
    let status = service.status().await;
    assert_eq!(status.phase, Phase::Downloading);
    assert_eq!(status.latest.as_deref(), Some("99.0.0"));
}

#[tokio::test]
async fn an_installation_may_start_during_a_check() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = Setup::test(Deployment::Standalone, true);
    setup.releases_api = Some(release_server(release_json("v99.0.0")).await);
    let service = UpdateService::for_tests(setup, dir.path());
    service.set_latest_for_tests(found("99.0.0")).await;

    let checking = service.clone();
    let check = tokio::spawn(async move { checking.check_for_tests().await });
    assert!(service.begin_install("99.0.0").await.is_ok());
    check.await.unwrap().unwrap();
    assert_eq!(service.status().await.phase, Phase::Downloading);
}

#[test]
fn the_new_binary_waits_next_to_the_executable() {
    let staged = super::binary::staged_path(std::path::Path::new("/opt/rustatio/rustatio-server"));
    assert_eq!(staged, std::path::Path::new("/opt/rustatio/.rustatio-server.update"));
    let other = super::binary::staged_path(std::path::Path::new("/opt/rustatio/server-2"));
    assert_eq!(other, std::path::Path::new("/opt/rustatio/.server-2.update"));
}
