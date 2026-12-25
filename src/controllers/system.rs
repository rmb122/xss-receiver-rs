use axum::{
    extract::{Query, State},
    http::header,
    response::IntoResponse,
};
use serde::Serialize;

use super::{
    AppError, Context,
    auth::AuthenticatedUser,
    log_query::{LogPage, PaginatedRequest, validate_pagination},
    user::check_admin,
};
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

/// List system logs.
#[utoipa::path(get, path = "/logs", params(PaginatedRequest), responses((status = OK, body = Response<LogPage<SystemLog>>)))]
pub async fn get_system_logs(
    State(ctx): State<Context>,
    AuthenticatedUser { user, .. }: AuthenticatedUser,
    Query(request): Query<PaginatedRequest>,
) -> Result<Response<LogPage<SystemLog>>, AppError> {
    check_admin(&user)?;

    validate_pagination(request.page, request.page_size)?;

    let mut conn = ctx.db_conn().await?;
    let (logs, total) =
        get_system_logs_paginated(&mut conn, request.page, request.page_size).await?;

    Ok(Response::ok().payload(LogPage {
        data: logs,
        total,
        page: request.page,
        page_size: request.page_size,
    }))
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

#[cfg(test)]
mod tests {
    use crate::controllers::{
        get_app_router,
        test_support::{get_json, jwt, with_database},
    };

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires PostgreSQL via TEST_DATABASE_URL"]
    async fn system_logs_reject_an_overflowing_offset() -> anyhow::Result<()> {
        with_database(async |ctx| {
            let token = jwt(&ctx, 1, "admin")?;
            let path = format!("/system/logs?page={}&page_size=2", i64::MAX);
            let result = get_json(&get_app_router(ctx), &path, &token).await?;
            anyhow::ensure!(result["msg"] == "page is too large");
            Ok(())
        })
        .await
    }
}
