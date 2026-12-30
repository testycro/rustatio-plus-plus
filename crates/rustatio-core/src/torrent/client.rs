use rand::RngExt;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Write};
use std::sync::{OnceLock, RwLock};

/// Built-in client definitions, used as the seed when nothing has been saved
/// yet (or when every saved definition is invalid).
const BUILTIN_CLIENTS_JSON: &str = include_str!("clients.default.json");

/// Identifier of an emulated client (e.g. `"qbittorrent"`).
///
/// Clients are no longer a closed list: any [`ClientDefinition`] present in the
/// active definitions can be selected. The identifier serializes as a plain
/// string, so existing configs and APIs are unchanged. An identifier that no
/// longer exists (client deleted) is not an error: it resolves to the default
/// client when a [`ClientConfig`] is built.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClientType(String);

/// Metadata about a torrent client for UI/API display
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientInfo {
    /// Machine-readable ID (e.g., "qbittorrent")
    pub id: String,
    /// Human-readable display name (e.g., "qBittorrent")
    pub name: String,
    /// Default version to use
    pub default_version: String,
    /// Available versions (newest first)
    pub versions: Vec<String>,
    /// Default port; `None` when the client does not define one
    pub default_port: Option<u16>,
}

/// How the 4-character version code of the peer ID is derived from the version string.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionScheme {
    /// Remove the dots ("3.5.5" -> "355")
    Digits,
    /// Concatenate major, minor and patch ("5.2.0" -> "520")
    #[default]
    MajorMinorPatch,
    /// Major followed by the minor zero-padded to 2 digits ("4.1.3" -> "410")
    MajorMinorPad2,
}

/// Full, data-driven description of an emulated client.
///
/// The list of definitions is persisted next to `default_config` in the state
/// file: add an entry to add a client, remove one to delete it. When nothing is
/// saved (or no saved entry is valid) `clients.default.json` is used.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientDefinition {
    /// Machine-readable ID: lowercase letters, digits, '-' or '_' (e.g. "qbittorrent")
    pub id: String,
    /// Human-readable display name
    pub name: String,
    /// Version used when none is requested
    pub default_version: String,
    /// Available versions (newest first)
    pub versions: Vec<String>,
    /// Port of this client. `None`: the preset's port is used, else 6881.
    #[serde(default)]
    pub default_port: Option<u16>,
    /// Client used when none is selected or when the selected one no longer exists.
    /// If several (or none) are flagged, the first flagged one (or the first client) wins.
    #[serde(default)]
    pub is_default: bool,
    /// Two-character client code used in the peer ID (e.g. "qB" -> "-qB5300-...")
    pub peer_id_code: String,
    /// User-Agent template, `{version}` is replaced by the emulated version
    pub user_agent: String,
    #[serde(default)]
    pub version_scheme: VersionScheme,
    /// Version code used when the version has too few components
    #[serde(default)]
    pub fallback_version_code: Option<String>,
    #[serde(default = "default_client_num_want")]
    pub num_want: u32,
    #[serde(default = "default_true")]
    pub supports_compact: bool,
    #[serde(default = "default_true")]
    pub supports_crypto: bool,
    #[serde(default = "default_http_version")]
    pub http_version: HttpVersion,
}

const fn default_client_num_want() -> u32 {
    200
}

const fn default_true() -> bool {
    true
}

const fn default_http_version() -> HttpVersion {
    HttpVersion::Http11
}

impl ClientDefinition {
    /// A definition is usable when it has everything needed to build a valid
    /// 20-character peer ID and a user agent.
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err(format!(
                "invalid client id '{}': use lowercase letters, digits, '-' or '_'",
                self.id
            ));
        }
        if self.name.trim().is_empty() {
            return Err(format!("client '{}': name is empty", self.id));
        }
        if self.default_version.trim().is_empty() {
            return Err(format!("client '{}': default_version is empty", self.id));
        }
        if self.versions.is_empty() {
            return Err(format!("client '{}': versions is empty", self.id));
        }
        if self.peer_id_code.chars().count() != 2
            || !self.peer_id_code.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return Err(format!(
                "client '{}': peer_id_code must be exactly 2 ASCII alphanumeric characters",
                self.id
            ));
        }
        if self.user_agent.trim().is_empty() {
            return Err(format!("client '{}': user_agent is empty", self.id));
        }
        Ok(())
    }

    pub fn info(&self) -> ClientInfo {
        ClientInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            default_version: self.default_version.clone(),
            versions: self.versions.clone(),
            default_port: self.default_port,
        }
    }

    /// Minimal definition used only if the embedded JSON is unreadable.
    fn placeholder(id: &str) -> Self {
        Self {
            id: id.to_string(),
            name: id.to_string(),
            default_version: "1.0.0".to_string(),
            versions: vec!["1.0.0".to_string()],
            default_port: None,
            is_default: true,
            peer_id_code: "XX".to_string(),
            user_agent: format!("{id}/{{version}}"),
            version_scheme: VersionScheme::default(),
            fallback_version_code: None,
            num_want: default_client_num_want(),
            supports_compact: true,
            supports_crypto: true,
            http_version: default_http_version(),
        }
    }

    fn version_code(&self, version: &str) -> String {
        let parts: Vec<&str> = version.split('.').collect();
        let fallback = || self.fallback_version_code.clone().unwrap_or_else(|| "0000".to_string());

        let code = match self.version_scheme {
            VersionScheme::Digits => version.replace('.', ""),
            VersionScheme::MajorMinorPatch => {
                if parts.len() >= 3 {
                    format!("{}{}{}", parts[0], parts[1], parts[2])
                } else {
                    fallback()
                }
            }
            VersionScheme::MajorMinorPad2 => {
                if parts.len() >= 2 {
                    format!("{}{}", parts[0], parts[1].pad_to_width_with_char(2, '0'))
                } else {
                    fallback()
                }
            }
        };

        // Pad to exactly 4 characters
        code.pad_to_width_with_char(4, '0')
    }

    /// Build the runtime configuration for this client at the given version.
    #[allow(clippy::literal_string_with_formatting_args)]
    pub fn to_config(&self, version: Option<String>) -> ClientConfig {
        let version = version.unwrap_or_else(|| self.default_version.clone());
        let padded_version = self.version_code(&version);

        ClientConfig {
            client_type: ClientType::new(self.id.clone()),
            peer_id_prefix: format!("-{}{padded_version}-", self.peer_id_code),
            user_agent: self.user_agent.replace("{version}", &version),
            version,
            http_version: self.http_version.clone(),
            num_want: self.num_want,
            supports_compact: self.supports_compact,
            supports_crypto: self.supports_crypto,
        }
    }
}

static BUILTIN_DEFINITIONS: OnceLock<Vec<ClientDefinition>> = OnceLock::new();
/// `None` means "use the built-in definitions".
static SAVED_DEFINITIONS: RwLock<Option<Vec<ClientDefinition>>> = RwLock::new(None);

/// Definitions shipped with the application (`clients.default.json`).
pub fn builtin_client_definitions() -> &'static [ClientDefinition] {
    BUILTIN_DEFINITIONS.get_or_init(|| {
        serde_json::from_str(BUILTIN_CLIENTS_JSON).unwrap_or_else(|e| {
            log::error!("Failed to parse built-in client definitions: {e}");
            Vec::new()
        })
    })
}

/// Replace the active client definitions (e.g. loaded from the state file).
///
/// Invalid entries are skipped with a warning (a later entry replaces an
/// earlier one with the same id). If nothing valid remains, the built-in
/// definitions are used. Returns the number of definitions accepted.
pub fn set_client_definitions(definitions: Vec<ClientDefinition>) -> usize {
    let mut accepted: Vec<ClientDefinition> = Vec::new();

    for definition in definitions {
        match definition.validate() {
            Ok(()) => {
                accepted.retain(|d| d.id != definition.id);
                accepted.push(definition);
            }
            Err(reason) => log::warn!("Ignoring invalid client definition: {reason}"),
        }
    }

    let count = accepted.len();
    if count == 0 {
        log::warn!("No valid client definition found, using the built-in ones");
    }

    if let Ok(mut saved) = SAVED_DEFINITIONS.write() {
        *saved = (count > 0).then_some(accepted);
    }
    count
}

/// Go back to the built-in definitions.
pub fn reset_client_definitions() {
    if let Ok(mut saved) = SAVED_DEFINITIONS.write() {
        *saved = None;
    }
}

/// Add a client, or replace the one with the same id.
pub fn upsert_client_definition(definition: ClientDefinition) -> Result<(), String> {
    update_definitions(|list| with_upserted(list, definition))
}

/// Delete a client. The last remaining client cannot be deleted.
pub fn remove_client_definition(id: &str) -> Result<(), String> {
    update_definitions(|list| without_client(list, id))
}

pub(super) fn update_definitions<F>(change: F) -> Result<(), String>
where
    F: FnOnce(Vec<ClientDefinition>) -> Result<Vec<ClientDefinition>, String>,
{
    let mut saved = SAVED_DEFINITIONS.write().map_err(|_| "client registry unavailable")?;
    let current = saved.clone().unwrap_or_else(|| builtin_client_definitions().to_vec());
    *saved = Some(change(current)?);
    Ok(())
}

fn with_upserted(
    mut list: Vec<ClientDefinition>,
    definition: ClientDefinition,
) -> Result<Vec<ClientDefinition>, String> {
    definition.validate()?;

    if definition.is_default {
        for existing in &mut list {
            existing.is_default = false;
        }
    }

    match list.iter_mut().find(|d| d.id == definition.id) {
        Some(existing) => *existing = definition,
        None => list.push(definition),
    }
    Ok(list)
}

fn without_client(
    mut list: Vec<ClientDefinition>,
    id: &str,
) -> Result<Vec<ClientDefinition>, String> {
    let before = list.len();
    list.retain(|d| d.id != id);

    if list.len() == before {
        return Err(format!("client '{id}' not found"));
    }
    if list.is_empty() {
        return Err("the last client cannot be deleted".to_string());
    }
    Ok(list)
}

/// All definitions currently in effect (saved ones, else built-in), in display order.
/// This is what gets persisted next to `default_config`.
pub fn client_definitions() -> Vec<ClientDefinition> {
    if let Ok(saved) = SAVED_DEFINITIONS.read() {
        if let Some(definitions) = saved.as_ref() {
            return definitions.clone();
        }
    }
    builtin_client_definitions().to_vec()
}

/// Definition of the client with this id, if it exists.
pub fn client_definition(id: &str) -> Option<ClientDefinition> {
    client_definitions().into_iter().find(|d| d.id == id)
}

/// Client used when none is selected: the one flagged `is_default`, else the first.
pub fn default_client_definition() -> ClientDefinition {
    let mut definitions = client_definitions();
    let index = definitions.iter().position(|d| d.is_default).unwrap_or(0);

    if index < definitions.len() {
        definitions.swap_remove(index)
    } else {
        ClientDefinition::placeholder("qbittorrent")
    }
}

impl ClientType {
    /// Wrap an identifier. It is not checked against the definitions.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Machine-readable ID of this client
    pub fn id(&self) -> &str {
        &self.0
    }

    /// Get all available client types
    pub fn all() -> Vec<Self> {
        client_definitions().into_iter().map(|d| Self(d.id)).collect()
    }

    /// Get all client type IDs as strings
    pub fn all_ids() -> Vec<String> {
        client_definitions().into_iter().map(|d| d.id).collect()
    }

    /// Get all client infos
    pub fn all_infos() -> Vec<ClientInfo> {
        client_definitions().iter().map(ClientDefinition::info).collect()
    }

    /// Parse a client type from its string ID (only if such a client exists)
    pub fn from_id(id: &str) -> Option<Self> {
        client_definition(id).map(|d| Self(d.id))
    }

    /// Definition of this client; an unknown id resolves to the default client
    pub fn definition(&self) -> ClientDefinition {
        client_definition(&self.0).unwrap_or_else(|| {
            log::warn!("Unknown client '{}', falling back to the default client", self.0);
            default_client_definition()
        })
    }

    /// Get full metadata for this client type
    pub fn info(&self) -> ClientInfo {
        self.definition().info()
    }
}

impl Default for ClientType {
    fn default() -> Self {
        Self(default_client_definition().id)
    }
}

impl fmt::Display for ClientType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub client_type: ClientType,
    pub version: String,
    pub peer_id_prefix: String,
    pub user_agent: String,
    pub http_version: HttpVersion,
    pub num_want: u32,
    pub supports_compact: bool,
    pub supports_crypto: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HttpVersion {
    Http10,
    Http11,
}

impl ClientConfig {
    /// Get configuration for a specific client, built from its active definition.
    ///
    /// When the client no longer exists, the default client is used at its own default
    /// version: the requested version belongs to the deleted client and would give the
    /// default client a peer ID and User-Agent that never existed.
    /// An empty version is no version: the forms send it while their list is not loaded.
    pub fn get(client_type: &ClientType, version: Option<String>) -> Self {
        let version = version.filter(|version| !version.trim().is_empty());
        client_definition(client_type.id()).map_or_else(
            || client_type.definition().to_config(None),
            |definition| definition.to_config(version),
        )
    }

    /// Generate a random peer ID based on this client config
    pub fn generate_peer_id(&self) -> String {
        let mut rng = rand::rng();
        let random_suffix: String = (0..12)
            .map(|_| {
                let chars = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
                chars[rng.random_range(0..chars.len())] as char
            })
            .collect();

        format!("{}{}", self.peer_id_prefix, random_suffix)
    }

    /// Generate a random key (8 hex characters)
    pub fn generate_key() -> String {
        let mut rng = rand::rng();
        (0..8).fold(String::new(), |mut acc, _| {
            let _ = write!(acc, "{:X}", rng.random_range(0..16));
            acc
        })
    }
}

trait PadString {
    fn pad_to_width_with_char(&self, width: usize, ch: char) -> String;
}

impl PadString for str {
    /// Works on characters: slicing bytes panicked (and aborted the whole process, see
    /// `panic = "abort"`) on a version holding a non-ASCII character.
    fn pad_to_width_with_char(&self, width: usize, ch: char) -> String {
        let mut padded: String = self.chars().take(width).collect();
        let len = padded.chars().count();
        padded.extend(std::iter::repeat_n(ch, width - len));
        padded
    }
}

#[cfg(test)]
mod tests;
