//! Updates of the server itself: status, mode and installation.
//!
//! Another site open in the browser cannot change the mode or start an installation, even
//! without `AUTH_TOKEN`: these routes only take a JSON body, which a page of another origin
//! can send only after a CORS preflight, refused unless `CORS_ALLOWED_ORIGINS` allows it. (A
//! comparison of `Origin` with `Host` would refuse the server's own page behind a reverse
//! proxy that rewrites `Host`, as nginx does by default.)

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::api::{
    common::{ApiError, ApiSuccess},
    ServerState,
};
use crate::updates::{InstallRefused, UpdateMode, UpdateStatus};

#[utoipa::path(
    get,
    path = "/server/update",
    tag = "updates",
    summary = "Server update status",
    description = "Version of the server, newer release found (checked at startup, then every 12 hours unless the mode is off), how the server is installed and the update mode.",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Update status", body = ApiSuccess<UpdateStatus>),
        (status = 401, description = "Unauthorized", body = ApiError)
    )
)]
pub async fn get_update_status(State(state): State<ServerState>) -> Response {
    ApiSuccess::response(state.updates.status().await)
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateSettingsRequest {
    pub mode: UpdateMode,
}

#[utoipa::path(
    put,
    path = "/server/update/settings",
    tag = "updates",
    summary = "Set the update mode",
    description = "auto: install new releases at once and restart; ask: offer them; notify: only tell; off: never check. auto and ask need the standalone binary in a writable folder.",
    security(("bearer_auth" = [])),
    request_body = UpdateSettingsRequest,
    responses(
        (status = 200, description = "Mode saved", body = ApiSuccess<UpdateStatus>),
        (status = 400, description = "Mode not possible here", body = ApiError),
        (status = 401, description = "Unauthorized", body = ApiError)
    )
)]
pub async fn set_update_settings(
    State(state): State<ServerState>,
    Json(request): Json<UpdateSettingsRequest>,
) -> Response {
    match state.updates.set_mode(request.mode).await {
        Ok(status) => ApiSuccess::response(status),
        Err(e) => ApiError::response(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct InstallUpdateRequest {
    /// The version found by the server, as a confirmation
    pub version: String,
}

#[utoipa::path(
    post,
    path = "/server/update",
    tag = "updates",
    summary = "Install the release found",
    description = "Downloads the standalone binary of the release, checks its SHA-256 and its version, then saves the state and restarts the server with it. Instances that were running start again. Poll GET /server/update until the version changes.",
    security(("bearer_auth" = [])),
    request_body = InstallUpdateRequest,
    responses(
        (status = 202, description = "Installation started", body = ApiSuccess<UpdateStatus>),
        (status = 401, description = "Unauthorized", body = ApiError),
        (status = 403, description = "The server cannot update itself", body = ApiError),
        (status = 409, description = "Other version, or an update in progress", body = ApiError)
    )
)]
pub async fn install_update(
    State(state): State<ServerState>,
    Json(request): Json<InstallUpdateRequest>,
) -> Response {
    let release = match state.updates.begin_install(&request.version).await {
        Ok(release) => release,
        Err(refused @ InstallRefused::Unsupported) => {
            return ApiError::response(StatusCode::FORBIDDEN, refused.to_string())
        }
        Err(refused) => return ApiError::response(StatusCode::CONFLICT, refused.to_string()),
    };
    let updates = state.updates.clone();
    tokio::spawn(async move {
        if let Err(e) = updates.finish_install(release).await {
            tracing::error!("Server update failed: {e}");
        }
    });
    (StatusCode::ACCEPTED, Json(ApiSuccess::new(state.updates.status().await))).into_response()
}

pub fn router() -> Router<ServerState> {
    Router::new()
        .route("/server/update", get(get_update_status).post(install_update))
        .route("/server/update/settings", put(set_update_settings))
}
