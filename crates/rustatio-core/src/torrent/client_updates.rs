//! Updates of the emulated clients.
//!
//! Versions newer than those of the saved client definitions are found in the catalog shipped
//! with this build (`clients.default.json`) or in the latest catalog of the project (the same
//! file on the main branch, kept up to date by the `auto-update-clients` workflow).
//!
//! Only new versions of clients the user has are offered: a client they deleted is never
//! brought back, and their own changes (names, ports, user agents...) are kept. Versions older
//! than the newest one they have are not offered either, so that a version they removed does not
//! come back at every check.

use serde::{Deserialize, Serialize};

use super::client::{builtin_client_definitions, client_definitions, update_definitions};
use super::ClientDefinition;

/// Latest catalog of the project.
pub const CLIENTS_CATALOG_URL: &str = "https://raw.githubusercontent.com/testycro/rustatio-plus-plus/main/crates/rustatio-core/src/torrent/clients.default.json";

/// Largest catalog accepted (the current one is a few kilobytes).
pub const MAX_CATALOG_BYTES: usize = 512 * 1024;

/// New versions of one client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientUpdate {
    pub id: String,
    pub name: String,
    /// Versions to add, newest first
    pub versions: Vec<String>,
}

fn version_parts(version: &str) -> Vec<u64> {
    version.split(|c: char| !c.is_ascii_digit()).filter_map(|part| part.parse().ok()).collect()
}

/// A version string fit for a peer ID and a user agent: short, with a digit, plain characters.
fn is_plausible_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 32
        && version.chars().any(|c| c.is_ascii_digit())
        && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
}

fn newest(versions: &[String]) -> Option<&String> {
    versions.iter().max_by_key(|version| version_parts(version))
}

/// Reads a catalog (the format of `clients.default.json`). Entries that are not valid client
/// definitions are left out.
pub fn parse_catalog(json: &str) -> Result<Vec<ClientDefinition>, String> {
    let entries: Vec<serde_json::Value> =
        serde_json::from_str(json).map_err(|e| format!("Invalid client catalog: {e}"))?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value::<ClientDefinition>(entry).ok())
        .filter(|definition| definition.validate().is_ok())
        .collect())
}

/// Versions of the catalogs newer than the newest version of each client of `current`.
pub fn pending_client_updates(
    current: &[ClientDefinition],
    catalogs: &[&[ClientDefinition]],
) -> Vec<ClientUpdate> {
    let mut updates = Vec::new();
    for definition in current {
        let newest_parts = newest(&definition.versions).map(|v| version_parts(v));
        let mut versions: Vec<String> = Vec::new();
        for catalog in catalogs {
            for entry in catalog.iter().filter(|entry| entry.id == definition.id) {
                for version in &entry.versions {
                    let is_newer =
                        newest_parts.as_ref().is_none_or(|parts| version_parts(version) > *parts);
                    if is_newer
                        && is_plausible_version(version)
                        && !definition.versions.contains(version)
                        && !versions.contains(version)
                    {
                        versions.push(version.clone());
                    }
                }
            }
        }
        if !versions.is_empty() {
            versions.sort_by_key(|version| std::cmp::Reverse(version_parts(version)));
            updates.push(ClientUpdate {
                id: definition.id.clone(),
                name: definition.name.clone(),
                versions,
            });
        }
    }
    updates
}

/// The definitions with the versions of `updates` added in front of their lists (they are all
/// newer). A client whose default version was its newest one follows the new newest version.
pub fn with_client_updates(
    mut definitions: Vec<ClientDefinition>,
    updates: &[ClientUpdate],
) -> Vec<ClientDefinition> {
    for definition in &mut definitions {
        let Some(update) = updates.iter().find(|update| update.id == definition.id) else {
            continue;
        };
        let mut added: Vec<String> = update
            .versions
            .iter()
            .filter(|version| {
                is_plausible_version(version) && !definition.versions.contains(version)
            })
            .cloned()
            .collect();
        if added.is_empty() {
            continue;
        }
        added.sort_by_key(|version| std::cmp::Reverse(version_parts(version)));

        let followed_newest = newest(&definition.versions) == Some(&definition.default_version);
        added.append(&mut definition.versions);
        definition.versions = added;
        if followed_newest {
            if let Some(newest) = newest(&definition.versions) {
                definition.default_version = newest.clone();
            }
        }
    }
    definitions
}

/// Updates offered for the client definitions in effect, from the catalog of this build and
/// `remote` (the latest catalog of the project, when it could be read).
pub fn pending_updates_for_current(remote: Option<&[ClientDefinition]>) -> Vec<ClientUpdate> {
    let current = client_definitions();
    let mut catalogs: Vec<&[ClientDefinition]> = vec![builtin_client_definitions()];
    if let Some(remote) = remote {
        catalogs.push(remote);
    }
    pending_client_updates(&current, &catalogs)
}

/// Adds the versions of `updates` to the client definitions in effect. Returns the number of
/// versions added. The caller saves the state.
pub fn apply_client_updates(updates: &[ClientUpdate]) -> Result<usize, String> {
    let before: usize = client_definitions().iter().map(|d| d.versions.len()).sum();
    update_definitions(|list| Ok(with_client_updates(list, updates)))?;
    let after: usize = client_definitions().iter().map(|d| d.versions.len()).sum();
    Ok(after.saturating_sub(before))
}

/// Downloads the latest catalog of the project.
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub async fn fetch_client_catalog(http: &reqwest::Client) -> Result<Vec<ClientDefinition>, String> {
    let response = http
        .get(CLIENTS_CATALOG_URL)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Could not download the client catalog: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("Could not download the client catalog: HTTP {}", response.status()));
    }
    let body = response
        .bytes()
        .await
        .map_err(|e| format!("Could not download the client catalog: {e}"))?;
    if body.len() > MAX_CATALOG_BYTES {
        return Err("The client catalog is too large".to_string());
    }
    let text = std::str::from_utf8(&body).map_err(|_| "The client catalog is not text")?;
    parse_catalog(text)
}

/// Result of a check: the updates offered, and why the latest catalog could not be read (the
/// catalog of this build is still used then).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClientUpdatesCheck {
    pub updates: Vec<ClientUpdate>,
    pub catalog_error: Option<String>,
}

/// How long a downloaded catalog is reused: several windows or tabs opened together download it
/// once.
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
const CATALOG_REUSE: std::time::Duration = std::time::Duration::from_mins(10);

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
static REMOTE_CATALOG: std::sync::Mutex<Option<(std::time::Instant, Vec<ClientDefinition>)>> =
    std::sync::Mutex::new(None);

/// Updates offered for the client definitions in effect, from the catalog of this build and the
/// latest catalog of the project (downloaded, or reused when recent).
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub async fn check_client_updates(http: &reqwest::Client) -> ClientUpdatesCheck {
    let cached = REMOTE_CATALOG
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .filter(|(at, _)| at.elapsed() < CATALOG_REUSE)
        .map(|(_, catalog)| catalog);

    let (remote, catalog_error) = match cached {
        Some(catalog) => (Some(catalog), None),
        None => match fetch_client_catalog(http).await {
            Ok(catalog) => {
                if let Ok(mut guard) = REMOTE_CATALOG.lock() {
                    *guard = Some((std::time::Instant::now(), catalog.clone()));
                }
                (Some(catalog), None)
            }
            Err(e) => {
                log::warn!("{e}");
                (None, Some(e))
            }
        },
    };

    ClientUpdatesCheck { updates: pending_updates_for_current(remote.as_deref()), catalog_error }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(id: &str, default_version: &str, versions: &[&str]) -> ClientDefinition {
        let mut definition = builtin_client_definitions()[0].clone();
        definition.id = id.to_string();
        definition.name = id.to_uppercase();
        definition.default_version = default_version.to_string();
        definition.versions = versions.iter().map(|v| (*v).to_string()).collect();
        definition
    }

    #[test]
    fn only_newer_versions_of_clients_the_user_has_are_offered() {
        let current = vec![client("qb", "5.3.1", &["5.3.1", "5.3.0"])];
        let catalog = vec![
            client("qb", "5.3.3", &["5.3.3", "5.3.2", "5.3.1", "5.2.9", "bad version!", ""]),
            // Deleted by the user: never brought back
            client("tr", "4.1.5", &["4.1.5"]),
        ];
        let updates = pending_client_updates(&current, &[&catalog]);
        assert_eq!(
            updates,
            vec![ClientUpdate {
                id: "qb".into(),
                name: "QB".into(),
                versions: vec!["5.3.3".into(), "5.3.2".into()],
            }]
        );
    }

    #[test]
    fn versions_of_several_catalogs_are_merged_once() {
        let current = vec![client("qb", "5.3.1", &["5.3.1"])];
        let builtin = vec![client("qb", "5.3.2", &["5.3.2", "5.3.1"])];
        let remote = vec![client("qb", "5.3.10", &["5.3.10", "5.3.2"])];
        let updates = pending_client_updates(&current, &[&builtin, &remote]);
        assert_eq!(updates[0].versions, vec!["5.3.10".to_string(), "5.3.2".to_string()]);
        // Nothing left once applied
        let applied = with_client_updates(current, &updates);
        assert_eq!(pending_client_updates(&applied, &[&builtin, &remote]), Vec::new());
    }

    #[test]
    fn applying_keeps_the_users_list_and_follows_the_newest_default() {
        let current = vec![
            client("qb", "5.3.1", &["5.3.1", "5.3.0"]),
            // The user chose an older default: it stays
            client("tr", "4.1.0", &["4.1.4", "4.1.0"]),
        ];
        let updates = vec![
            ClientUpdate { id: "qb".into(), name: "QB".into(), versions: vec!["5.3.2".into()] },
            ClientUpdate { id: "tr".into(), name: "TR".into(), versions: vec!["4.1.5".into()] },
        ];
        let applied = with_client_updates(current, &updates);
        assert_eq!(applied[0].versions, vec!["5.3.2", "5.3.1", "5.3.0"]);
        assert_eq!(applied[0].default_version, "5.3.2");
        assert_eq!(applied[1].versions, vec!["4.1.5", "4.1.4", "4.1.0"]);
        assert_eq!(applied[1].default_version, "4.1.0");
        assert!(applied.iter().all(|definition| definition.validate().is_ok()));
    }

    #[test]
    fn the_shipped_catalog_parses_and_a_broken_one_is_refused() {
        let shipped = parse_catalog(include_str!("clients.default.json")).unwrap_or_default();
        assert_eq!(shipped.len(), builtin_client_definitions().len());
        assert!(parse_catalog("not json").is_err());
        // An invalid entry is left out, the others are kept
        let json = r#"[{"id": "Bad Id"}, {"id": "x"}]"#;
        assert!(parse_catalog(json).is_ok_and(|catalog| catalog.is_empty()));
    }

    #[test]
    fn the_shipped_catalog_offers_nothing_to_its_own_definitions() {
        let builtin = builtin_client_definitions();
        assert_eq!(pending_client_updates(builtin, &[builtin]), Vec::new());
    }
}
