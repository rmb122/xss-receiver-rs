use axum::{
    extract::{Query, State},
    http::header,
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};

use super::{AppError, Context, auth::AuthenticatedUser, user::check_admin};
use crate::{
    db::system_log::{helper::get_system_logs_paginated, model::SystemLog},
    utils::response::Response,
};

const SKILL_ARCHIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/xss-receiver-skill.zip"));

#[derive(Serialize, utoipa::ToSchema)]
pub struct SystemMeta {
    /// Public HTTP base URL, including the proxy prefix, without a trailing slash.
    public_url: Option<String>,
    /// Whether the DNS listener is enabled, independently of the public domain.
    dns_enabled: bool,
    /// Public DNS domain, or null if unset or the listener is disabled.
    public_domain: Option<String>,
}

/// Get public addresses and DNS availability.
#[utoipa::path(get, path = "/meta", responses((status = OK, body = Response<SystemMeta>)))]
pub async fn get_meta(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
) -> Response<SystemMeta> {
    let config = &ctx.config;
    Response::ok().payload(SystemMeta {
        public_url: config
            .http_server
            .normalized_public_url()
            .map(str::to_owned),
        dns_enabled: config.dns_server.enabled(),
        public_domain: config
            .dns_server
            .active_domain()
            .map(|domain| domain.to_ascii()),
    })
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct PaginatedSystemLogResponse {
    pub data: Vec<SystemLog>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Deserialize, utoipa::ToSchema, utoipa::IntoParams)]
pub struct PaginatedRequest {
    #[serde(default = "default_page")]
    pub page: i64,
    #[serde(default = "default_page_size")]
    pub page_size: i64,
}

fn default_page() -> i64 {
    1
}

fn default_page_size() -> i64 {
    20
}

/// List system logs.
#[utoipa::path(get, path = "/logs", params(PaginatedRequest), responses((status = OK, body = Response<PaginatedSystemLogResponse>)))]
pub async fn get_system_logs(
    State(ctx): State<Context>,
    AuthenticatedUser { user, .. }: AuthenticatedUser,
    Query(request): Query<PaginatedRequest>,
) -> Result<Response<PaginatedSystemLogResponse>, AppError> {
    check_admin(&user)?;

    if request.page < 1 {
        return Err(anyhow::anyhow!("page must be greater than 0").into());
    }
    if request.page_size < 1 || request.page_size > 500 {
        return Err(anyhow::anyhow!("page_size must be between 1 and 500").into());
    }

    let mut conn = ctx.db_conn().await?;
    let (logs, total) =
        get_system_logs_paginated(&mut conn, request.page, request.page_size).await?;

    Ok(
        Response::<PaginatedSystemLogResponse>::ok().payload(PaginatedSystemLogResponse {
            data: logs,
            total,
            page: request.page,
            page_size: request.page_size,
        }),
    )
}

/// Download the bundled Agent Skill.
#[utoipa::path(
    get,
    path = "/skill",
    responses((status = OK, description = "Agent Skill ZIP archive", body = Vec<u8>, content_type = "application/zip"))
)]
pub async fn download_skill(_user: AuthenticatedUser) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"xss-receiver-skill.zip\"",
            ),
        ],
        SKILL_ARCHIVE,
    )
}
