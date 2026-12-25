use std::borrow::Cow;

use anyhow::ensure;
use axum::{
    Json,
    extract::{Path, State},
    http::HeaderValue,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{AppError, Context, auth::AuthenticatedUser};
use crate::{
    db::webhook::{
        helper,
        model::{Protocol, WebhookHandlerKind, WebhookInfo},
    },
    dispatcher::DnsResponse,
    startup_config::StartupConfig,
    utils::response::Response,
};

const TEXT_PLAIN: &str = "text/plain; charset=utf-8";

fn public_base(config: &StartupConfig, protocol: Protocol) -> Option<Cow<'_, str>> {
    match protocol {
        Protocol::Http if !config.http_server.listen.is_empty() => config
            .http_server
            .normalized_public_url()
            .map(Cow::Borrowed),
        Protocol::Dns => Some(Cow::Owned(config.dns_server.active_domain()?.to_ascii())),
        _ => None,
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateWebhook {
    protocol: Protocol,
    /// Lifetime in seconds. Omit for the server default.
    #[schema(minimum = 1)]
    ttl: Option<i64>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ReplaceHandler {
    handler_kind: WebhookHandlerKind,
    handler: String,
    /// Script timeout in milliseconds. Omit for the server default.
    #[schema(minimum = 1)]
    timeout: Option<i32>,
    /// Only used by static HTTP responses.
    content_type: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WebhookSummary {
    id: i32,
    protocol: Protocol,
    handler_kind: WebhookHandlerKind,
    /// Script timeout in milliseconds. Zero uses the server default.
    timeout: i32,
    content_type: Option<String>,
    create_time: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    /// Unavailable when the protocol was disabled after creation.
    address: Option<String>,
}

impl WebhookSummary {
    fn new(info: WebhookInfo, config: &StartupConfig) -> Self {
        let address = public_base(config, info.protocol).map(|base| match info.protocol {
            Protocol::Http => format!("{base}/{}", info.slug),
            Protocol::Dns => format!("{}.{base}", info.slug),
        });
        Self {
            id: info.id,
            protocol: info.protocol,
            handler_kind: info.handler_kind,
            timeout: info.timeout,
            content_type: info.content_type,
            create_time: info.create_time,
            expires_at: info.expires_at,
            address,
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WebhookDetail {
    #[serde(flatten)]
    summary: WebhookSummary,
    handler: String,
}

/// Allocate a temporary HTTP or DNS webhook.
#[utoipa::path(post, path = "/", responses((status = OK, body = Response<WebhookSummary>)))]
pub async fn create(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Json(req): Json<CreateWebhook>,
) -> Result<Response<WebhookSummary>, AppError> {
    let ttl = ctx.config.webhook.ttl(req.ttl)?;
    if public_base(&ctx.config, req.protocol).is_none() {
        let name = match req.protocol {
            Protocol::Http => "HTTP",
            Protocol::Dns => "DNS",
        };
        return Err(anyhow::anyhow!("{name} webhooks are disabled").into());
    }
    let (handler, content_type) = match req.protocol {
        Protocol::Http => ("", Some(TEXT_PLAIN)),
        Protocol::Dns => ("{}", None),
    };
    let mut conn = ctx.db_conn().await?;
    let info = helper::create(&mut conn, req.protocol, ttl, handler, content_type).await?;
    Ok(Response::ok().payload(WebhookSummary::new(info, &ctx.config)))
}

/// List live webhooks without their handler source.
#[utoipa::path(get, path = "/", responses((status = OK, body = Response<Vec<WebhookSummary>>)))]
pub async fn list(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
) -> Result<Response<Vec<WebhookSummary>>, AppError> {
    let mut conn = ctx.db_conn().await?;
    let webhooks = helper::list(&mut conn)
        .await?
        .into_iter()
        .map(|info| WebhookSummary::new(info, &ctx.config))
        .collect();
    Ok(Response::ok().payload(webhooks))
}

/// Get a live webhook including its handler.
#[utoipa::path(get, path = "/{id}", params(("id" = i32, Path)), responses((status = OK, body = Response<WebhookDetail>)))]
pub async fn get(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Path(id): Path<i32>,
) -> Result<Response<WebhookDetail>, AppError> {
    let mut conn = ctx.db_conn().await?;
    let hook = helper::find(&mut conn, id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("webhook not found or expired"))?;
    Ok(Response::ok().payload(WebhookDetail {
        summary: WebhookSummary::new(hook.info, &ctx.config),
        handler: hook.handler,
    }))
}

impl ReplaceHandler {
    fn validate(&self, protocol: Protocol) -> anyhow::Result<Option<&str>> {
        match (protocol, self.handler_kind) {
            (Protocol::Http, WebhookHandlerKind::Static) => {
                let value = self.content_type.as_deref().unwrap_or(TEXT_PLAIN);
                ensure!(
                    HeaderValue::from_str(value).is_ok()
                        && value.parse::<mime_guess::Mime>().is_ok(),
                    "invalid content_type"
                );
                Ok(Some(value))
            }
            (Protocol::Dns, WebhookHandlerKind::Static) => {
                serde_json::from_str::<DnsResponse>(&self.handler)?;
                Ok(None)
            }
            (_, WebhookHandlerKind::Script) => Ok(None),
        }
    }
}

/// Replace the text handler without changing the address or expiry.
#[utoipa::path(patch, path = "/{id}", params(("id" = i32, Path)), responses((status = OK, body = Response<WebhookSummary>)))]
pub async fn update(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Path(id): Path<i32>,
    Json(req): Json<ReplaceHandler>,
) -> Result<Response<WebhookSummary>, AppError> {
    let timeout = ctx.config.script.timeout_for_storage(req.timeout)?;
    let mut conn = ctx.db_conn().await?;
    let hook = helper::find(&mut conn, id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("webhook not found or expired"))?;
    let content_type = req.validate(hook.info.protocol)?;
    let info = helper::replace_handler(
        &mut conn,
        id,
        req.handler_kind,
        &req.handler,
        timeout,
        content_type,
    )
    .await?;
    Ok(Response::ok().payload(WebhookSummary::new(info, &ctx.config)))
}

/// Release a webhook, retaining request logs.
#[utoipa::path(delete, path = "/{id}", params(("id" = i32, Path)), responses((status = OK, body = Response<bool>)))]
pub async fn delete(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Path(id): Path<i32>,
) -> Result<Response<bool>, AppError> {
    let mut conn = ctx.db_conn().await?;
    if !helper::delete(&mut conn, id).await? {
        return Err(anyhow::anyhow!("webhook not found").into());
    }
    Ok(Response::ok().payload(true))
}

#[cfg(test)]
mod tests {
    use axum::{
        Router,
        body::{Body, to_bytes},
        extract::ConnectInfo,
        http::Request,
    };
    use chrono::Utc;
    use diesel::prelude::*;
    use diesel_async::RunQueryDsl;
    use hickory_proto::rr::Name;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::{
        controllers::{
            get_app_router,
            test_support::{call, jwt, request, with_database},
        },
        db::schema::webhook,
        dispatcher::normalize_dns_name,
    };

    async fn add_matching_route(
        app: &Router,
        token: &str,
        endpoint: &str,
        pattern: &str,
    ) -> anyhow::Result<()> {
        let route = json!({
            "pattern_kind":"PLAIN", "pattern":pattern, "priority":i32::MAX, "timeout":1000,
            "catalog":"", "handler_kind":"NONE", "handler":"", "write_log":true, "comment":""
        });
        anyhow::ensure!(call(app, request("POST", endpoint, token, route)).await?["code"] == 200);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires PostgreSQL via TEST_DATABASE_URL"]
    async fn idn_webhook_matches_subdomains_and_loses_its_address_when_disabled()
    -> anyhow::Result<()> {
        with_database(async |mut ctx| {
            let config = std::sync::Arc::make_mut(&mut ctx.config);
            config.dns_server.public_domain = Some(Name::from_ascii("xn--fsqu00a.example")?);
            config.dns_server.listen = "127.0.0.1:0".into();
            let token = jwt(&ctx, 1, "admin")?;
            let app = get_app_router(ctx.clone());
            let created = call(
                &app,
                request("POST", "/webhook", &token, json!({"protocol":"DNS"})),
            )
            .await?;
            let id = created["payload"]["id"].as_i64().unwrap() as i32;
            let address = created["payload"]["address"].as_str().unwrap();
            let slug = {
                let mut conn = ctx.db_conn().await?;
                helper::find(&mut conn, id).await?.unwrap().info.slug
            };
            anyhow::ensure!(address == format!("{slug}.xn--fsqu00a.example"));
            anyhow::ensure!(created["payload"].get("slug").is_none());
            let name = Name::from_ascii(format!("sub.{address}."))?;
            let query_name = normalize_dns_name(&name.to_utf8());
            add_matching_route(&app, &token, "/dns_route", &query_name).await?;
            let route = ctx.resolve_dns(&name, &query_name).await?.unwrap();
            anyhow::ensure!(route.webhook_id == Some(id));

            // A literal dot inside a label does not start a new webhook slug label.
            let name = Name::from_ascii(format!(r"sub\.{address}."))?;
            let query_name = normalize_dns_name(&name.to_utf8());
            add_matching_route(&app, &token, "/dns_route", &query_name).await?;
            let route = ctx.resolve_dns(&name, &query_name).await?.unwrap();
            anyhow::ensure!(route.webhook_id.is_none());

            std::sync::Arc::make_mut(&mut ctx.config)
                .dns_server
                .listen
                .clear();
            let disabled = get_app_router(ctx);
            let meta = call(
                &disabled,
                request("GET", "/system/meta", &token, Value::Null),
            )
            .await?;
            anyhow::ensure!(meta["payload"]["dns_enabled"] == false);
            anyhow::ensure!(meta["payload"]["public_domain"].is_null());
            let list = call(&disabled, request("GET", "/webhook", &token, Value::Null)).await?;
            anyhow::ensure!(
                list["payload"][0]["id"] == id && list["payload"][0]["address"].is_null()
            );
            Ok(())
        })
        .await
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires PostgreSQL via TEST_DATABASE_URL"]
    async fn expiry_and_slug_reuse_preserve_separate_webhook_logs() -> anyhow::Result<()> {
        with_database(async |mut ctx| {
            std::sync::Arc::make_mut(&mut ctx.config)
                .http_server
                .public_url = Some("https://example.org/abc/".parse()?);
            let token = jwt(&ctx, 1, "admin")?;
            let app = get_app_router(ctx.clone());
            let created = call(
                &app,
                request("POST", "/webhook", &token, json!({"protocol":"HTTP"})),
            )
            .await?;
            let id = created["payload"]["id"].as_i64().unwrap() as i32;
            let mut conn = ctx.db_conn().await?;
            let slug = helper::find(&mut conn, id).await?.unwrap().info.slug;
            let base = format!("/{slug}");
            anyhow::ensure!(created["payload"].get("slug").is_none());
            anyhow::ensure!(
                created["payload"]["address"] == format!("https://example.org/abc{base}")
            );
            anyhow::ensure!(ctx.resolve_http(&base).await?.is_some());
            anyhow::ensure!(ctx.resolve_http(&format!("/abc{base}")).await?.is_none());
            anyhow::ensure!(ctx.resolve_http(&format!("/{id}")).await?.is_none());
            let path = format!("{base}/page");
            add_matching_route(&app, &token, "/http_route", &path).await?;
            let update =
                json!({"handler_kind":"STATIC", "handler":"hello", "content_type":"text/html"});
            let saved = call(
                &app,
                request("PATCH", &format!("/webhook/{id}"), &token, update),
            )
            .await?;
            anyhow::ensure!(saved["payload"]["expires_at"] == created["payload"]["expires_at"]);
            anyhow::ensure!(saved["payload"]["address"] == created["payload"]["address"]);

            let callback = || {
                let req = Request::builder()
                    .uri(&path)
                    .extension(ConnectInfo(
                        "127.0.0.1:12345".parse::<std::net::SocketAddr>().unwrap(),
                    ))
                    .body(Body::empty())
                    .unwrap();
                app.clone().oneshot(req)
            };
            let response = callback().await?;
            anyhow::ensure!(response.headers()["content-type"] == "text/html");
            anyhow::ensure!(to_bytes(response.into_body(), 100).await? == "hello");
            diesel::update(webhook::table.find(id))
                .set(webhook::expires_at.eq(Utc::now()))
                .execute(&mut conn)
                .await?;
            anyhow::ensure!(callback().await?.status() == 404);
            let list = call(&app, request("GET", "/webhook", &token, Value::Null)).await?;
            anyhow::ensure!(list["payload"] == json!([]));
            anyhow::ensure!(helper::delete_expired(&mut conn).await? == 1);
            let query = format!("/http_log?filter=webhook_id%3D{id}");
            let logs = call(&app, request("GET", &query, &token, Value::Null)).await?;
            anyhow::ensure!(
                logs["payload"]["total"] == 1
                    && logs["payload"]["data"][0]["path"] == path
                    && logs["payload"]["data"][0]["webhook_id"] == id
            );

            let reused = call(
                &app,
                request("POST", "/webhook", &token, json!({"protocol":"HTTP"})),
            )
            .await?;
            let new_id = reused["payload"]["id"].as_i64().unwrap() as i32;
            anyhow::ensure!(new_id > id);
            // Reproduce a future random allocation of the expired webhook's slug.
            diesel::update(webhook::table.find(new_id))
                .set(webhook::slug.eq(&slug))
                .execute(&mut conn)
                .await?;
            let detail = call(
                &app,
                request("GET", &format!("/webhook/{new_id}"), &token, Value::Null),
            )
            .await?;
            anyhow::ensure!(detail["payload"]["address"] == created["payload"]["address"]);
            anyhow::ensure!(detail["payload"].get("slug").is_none());
            anyhow::ensure!(callback().await?.status() == 200);
            for expected_id in [id, new_id] {
                let query = format!("/http_log?filter=webhook_id%3D{expected_id}");
                let logs = call(&app, request("GET", &query, &token, Value::Null)).await?;
                anyhow::ensure!(logs["payload"]["total"] == 1);
                anyhow::ensure!(logs["payload"]["data"][0]["webhook_id"] == expected_id);
            }
            let released = call(
                &app,
                request("DELETE", &format!("/webhook/{new_id}"), &token, Value::Null),
            )
            .await?;
            anyhow::ensure!(released["payload"] == true);
            anyhow::ensure!(callback().await?.status() == 404);
            Ok(())
        })
        .await
    }
}
