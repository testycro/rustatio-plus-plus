//! `BitTorrent` client information endpoints.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Response,
    routing::{delete, get, post, put},
    Json, Router,
};
use rustatio_core::{ClientDefinition, ClientType, ClientUpdate};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::api::{
    common::{ApiError, ApiSuccess, EmptyData},
    ServerState,
};

#[derive(Serialize, ToSchema)]
pub struct ClientInfoResponse {
    pub id: String,
    pub name: String,
    pub default_version: String,
    pub versions: Vec<String>,
    pub default_port: Option<u16>,
}

impl From<rustatio_core::ClientInfo> for ClientInfoResponse {
    fn from(info: rustatio_core::ClientInfo) -> Self {
        Self {
            id: info.id,
            name: info.name,
            default_version: info.default_version,
            versions: info.versions,
            default_port: info.default_port,
        }
    }
}

#[utoipa::path(
    get,
    path = "/clients",
    tag = "clients",
    summary = "Get available client types",
    description = "Returns a list of BitTorrent client type IDs that can be emulated.",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "List of client type IDs", body = ApiSuccess<Vec<String>>),
        (status = 401, description = "Unauthorized", body = crate::api::common::ApiError)
    )
)]
pub async fn get_client_types() -> Response {
    ApiSuccess::response(ClientType::all_ids())
}

#[utoipa::path(
    get,
    path = "/clients/info",
    tag = "clients",
    summary = "Get detailed client information",
    description = "Returns detailed information about all available BitTorrent clients including versions and default ports.",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "List of client information", body = ApiSuccess<Vec<ClientInfoResponse>>),
        (status = 401, description = "Unauthorized", body = crate::api::common::ApiError)
    )
)]
pub async fn get_client_infos() -> Response {
    let infos: Vec<ClientInfoResponse> =
        ClientType::all_infos().into_iter().map(std::convert::Into::into).collect();
    ApiSuccess::response(infos)
}

#[utoipa::path(
    get,
    path = "/clients/definitions",
    tag = "clients",
    summary = "List client definitions",
    description = "Returns the full definition of every emulated client (peer ID code, user agent, versions...). These are stored in the state file next to the default configuration.",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Client definitions", body = ApiSuccess<Vec<Object>>),
        (status = 401, description = "Unauthorized", body = ApiError)
    )
)]
pub async fn get_client_definitions() -> Response {
    ApiSuccess::response(rustatio_core::client_definitions())
}

#[utoipa::path(
    put,
    path = "/clients/definitions/{id}",
    tag = "clients",
    summary = "Create or update a client",
    description = "Adds a new emulated client, or replaces the one with this id. Running instances keep their current peer ID until their configuration is updated.",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Client ID (lowercase letters, digits, '-' or '_')")),
    request_body(content = Object, description = "Client definition"),
    responses(
        (status = 200, description = "Client saved", body = ApiSuccess<EmptyData>),
        (status = 400, description = "Invalid client definition", body = ApiError),
        (status = 401, description = "Unauthorized", body = ApiError),
        (status = 500, description = "Failed to save state", body = ApiError)
    )
)]
pub async fn upsert_client_definition(
    State(state): State<ServerState>,
    Path(id): Path<String>,
    Json(mut definition): Json<ClientDefinition>,
) -> Response {
    definition.id = id;

    if let Err(e) = rustatio_core::upsert_client_definition(definition) {
        return ApiError::response(StatusCode::BAD_REQUEST, e);
    }

    match state.app.save_state().await {
        Ok(()) => ApiSuccess::response(EmptyData {}),
        Err(e) => ApiError::response(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[utoipa::path(
    delete,
    path = "/clients/definitions/{id}",
    tag = "clients",
    summary = "Delete a client",
    description = "Removes an emulated client. Instances still using it fall back to the default client. The last remaining client cannot be deleted.",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Client ID")),
    responses(
        (status = 200, description = "Client deleted", body = ApiSuccess<EmptyData>),
        (status = 400, description = "The last client cannot be deleted", body = ApiError),
        (status = 401, description = "Unauthorized", body = ApiError),
        (status = 404, description = "Client not found", body = ApiError),
        (status = 500, description = "Failed to save state", body = ApiError)
    )
)]
pub async fn delete_client_definition(
    State(state): State<ServerState>,
    Path(id): Path<String>,
) -> Response {
    if rustatio_core::client_definition(&id).is_none() {
        return ApiError::response(StatusCode::NOT_FOUND, format!("client '{id}' not found"));
    }

    if let Err(e) = rustatio_core::remove_client_definition(&id) {
        return ApiError::response(StatusCode::BAD_REQUEST, e);
    }

    match state.app.save_state().await {
        Ok(()) => ApiSuccess::response(EmptyData {}),
        Err(e) => ApiError::response(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[utoipa::path(
    get,
    path = "/clients/updates",
    tag = "clients",
    summary = "New client versions",
    description = "Versions newer than those of the saved client definitions, found in the catalog of this build and in the latest catalog of the project (downloaded, reused for 10 minutes). Only clients that exist are offered. catalog_error tells why the latest catalog could not be read.",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Updates offered", body = ApiSuccess<Object>),
        (status = 401, description = "Unauthorized", body = ApiError)
    )
)]
pub async fn get_client_updates(State(state): State<ServerState>) -> Response {
    let http = state.app.http_client().await;
    ApiSuccess::response(rustatio_core::check_client_updates(&http).await)
}

#[derive(Deserialize, ToSchema)]
pub struct ApplyClientUpdatesRequest {
    #[schema(value_type = Vec<Object>)]
    pub updates: Vec<ClientUpdate>,
}

#[derive(Serialize, ToSchema)]
pub struct ApplyClientUpdatesResponse {
    /// Number of versions added
    pub added: usize,
}

#[utoipa::path(
    post,
    path = "/clients/updates",
    tag = "clients",
    summary = "Add new client versions",
    description = "Adds the given versions to the client definitions and saves them. Instances keep their version; a client whose default version was its newest one follows the new newest version.",
    security(("bearer_auth" = [])),
    request_body(content = Object, description = "{ updates: [{ id, name, versions }] }"),
    responses(
        (status = 200, description = "Versions added", body = ApiSuccess<ApplyClientUpdatesResponse>),
        (status = 400, description = "Invalid request", body = ApiError),
        (status = 401, description = "Unauthorized", body = ApiError),
        (status = 500, description = "Failed to save state", body = ApiError)
    )
)]
pub async fn apply_client_updates(
    State(state): State<ServerState>,
    Json(request): Json<ApplyClientUpdatesRequest>,
) -> Response {
    let added = match rustatio_core::apply_client_updates(&request.updates) {
        Ok(added) => added,
        Err(e) => return ApiError::response(StatusCode::BAD_REQUEST, e),
    };
    match state.app.save_state().await {
        Ok(()) => ApiSuccess::response(ApplyClientUpdatesResponse { added }),
        Err(e) => ApiError::response(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

pub fn router() -> Router<ServerState> {
    Router::new()
        .route("/clients", get(get_client_types))
        .route("/clients/info", get(get_client_infos))
        .route("/clients/definitions", get(get_client_definitions))
        .route("/clients/definitions/{id}", put(upsert_client_definition))
        .route("/clients/definitions/{id}", delete(delete_client_definition))
        .route("/clients/updates", get(get_client_updates))
        .route("/clients/updates", post(apply_client_updates))
}

#[cfg(test)]
mod tests {
    use super::ApplyClientUpdatesRequest;
    use crate::api::ApiDoc;
    use utoipa::OpenApi;

    #[test]
    fn apply_request_reads_the_updates_offered() -> Result<(), serde_json::Error> {
        let request: ApplyClientUpdatesRequest = serde_json::from_value(serde_json::json!({
            "updates": [{ "id": "qbittorrent", "name": "qBittorrent", "versions": ["9.9.9"] }]
        }))?;

        assert_eq!(request.updates.len(), 1);
        assert_eq!(request.updates[0].id, "qbittorrent");
        assert_eq!(request.updates[0].versions, ["9.9.9"]);
        Ok(())
    }

    #[test]
    fn client_updates_are_documented() {
        let doc = ApiDoc::openapi();
        let path = doc.paths.paths.get("/clients/updates");

        assert!(path.is_some_and(|item| item.get.is_some() && item.post.is_some()));
    }
}
