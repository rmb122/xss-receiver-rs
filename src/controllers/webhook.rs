use std::borrow::Cow;

use anyhow::ensure;
use axum::{
    Json,
    extract::{Path, State},
    http::HeaderValue,
};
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
    let webhook = &config.webhook;
    match protocol {
        Protocol::Http if !config.http_server.listen.is_empty() => {
            let url = webhook.http_url.as_ref()?;
            Some(Cow::Borrowed(url.as_str().trim_end_matches('/')))
        }
        Protocol::Dns if !config.dns_server.listen.is_empty() => {
            Some(Cow::Owned(webhook.dns_domain.as_ref()?.to_ascii()))
        }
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
    #[serde(flatten)]
    info: WebhookInfo,
    /// Unavailable when the protocol was disabled after creation.
    address: Option<String>,
}

impl WebhookSummary {
    fn new(info: WebhookInfo, config: &StartupConfig) -> Self {
        let address = public_base(config, info.protocol).map(|base| match info.protocol {
            Protocol::Http => format!("{base}/{}", info.id),
            Protocol::Dns => format!("{}.{base}", info.id),
        });
        Self { info, address }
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
#[utoipa::path(get, path = "/{id}", params(("id" = String, Path)), responses((status = OK, body = Response<WebhookDetail>)))]
pub async fn get(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Response<WebhookDetail>, AppError> {
    let mut conn = ctx.db_conn().await?;
    let hook = helper::find(&mut conn, &id)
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
#[utoipa::path(patch, path = "/{id}", params(("id" = String, Path)), responses((status = OK, body = Response<WebhookSummary>)))]
pub async fn update(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Path(id): Path<String>,
    Json(req): Json<ReplaceHandler>,
) -> Result<Response<WebhookSummary>, AppError> {
    let timeout = ctx.config.script.timeout_for_storage(req.timeout)?;
    let mut conn = ctx.db_conn().await?;
    let hook = helper::find(&mut conn, &id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("webhook not found or expired"))?;
    let content_type = req.validate(hook.info.protocol)?;
    let info = helper::replace_handler(
        &mut conn,
        &id,
        req.handler_kind,
        &req.handler,
        timeout,
        content_type,
    )
    .await?;
    Ok(Response::ok().payload(WebhookSummary::new(info, &ctx.config)))
}

/// Release a webhook, retaining request logs.
#[utoipa::path(delete, path = "/{id}", params(("id" = String, Path)), responses((status = OK, body = Response<bool>)))]
pub async fn delete(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Path(id): Path<String>,
) -> Result<Response<bool>, AppError> {
    let mut conn = ctx.db_conn().await?;
    if !helper::delete(&mut conn, &id).await? {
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
            config.webhook = toml::from_str(r#"dns_domain = "XN--FSQU00A.Example.""#)?;
            config.dns_server.listen = "127.0.0.1:0".into();
            let token = jwt(&ctx, 1, "admin")?;
            let app = get_app_router(ctx.clone());
            let created = call(
                &app,
                request("POST", "/webhook", &token, json!({"protocol":"DNS"})),
            )
            .await?;
            let id = created["payload"]["id"].as_str().unwrap();
            let address = created["payload"]["address"].as_str().unwrap();
            anyhow::ensure!(address == format!("{id}.xn--fsqu00a.example"));
            let name = Name::from_ascii(format!("sub.{address}."))?;
            let query_name = normalize_dns_name(&name.to_utf8());
            add_matching_route(&app, &token, "/dns_route", &query_name).await?;
            let route = ctx.resolve_dns(&name, &query_name).await?.unwrap();
            anyhow::ensure!(route.webhook_id.as_deref() == Some(id));

            // A literal dot inside a label does not start a new webhook ID label.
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
    async fn expiry_restores_the_ordinary_route_and_preserves_webhook_logs() -> anyhow::Result<()> {
        with_database(async |mut ctx| {
            std::sync::Arc::make_mut(&mut ctx.config).webhook.http_url =
                Some("https://example.org/abc/".parse()?);
            let token = jwt(&ctx, 1, "admin")?;
            let app = get_app_router(ctx.clone());
            let created = call(
                &app,
                request("POST", "/webhook", &token, json!({"protocol":"HTTP"})),
            )
            .await?;
            let id = created["payload"]["id"].as_str().unwrap();
            let base = format!("/abc/{id}");
            anyhow::ensure!(created["payload"]["address"] == format!("https://example.org{base}"));
            anyhow::ensure!(ctx.resolve_http(&base).await?.is_some());
            anyhow::ensure!(ctx.resolve_http(&format!("/{id}")).await?.is_none());
            anyhow::ensure!(ctx.resolve_http(&format!("/abc2/{id}")).await?.is_none());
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
            let mut conn = ctx.db_conn().await?;
            diesel::update(webhook::table.find(id))
                .set(webhook::expires_at.eq(Utc::now()))
                .execute(&mut conn)
                .await?;
            anyhow::ensure!(callback().await?.status() == 404);
            let list = call(&app, request("GET", "/webhook", &token, Value::Null)).await?;
            anyhow::ensure!(list["payload"] == json!([]));
            anyhow::ensure!(helper::delete_expired(&mut conn).await? == 1);
            let query = format!("/http_log?filter=webhook_id%3D%22{id}%22");
            let logs = call(&app, request("GET", &query, &token, Value::Null)).await?;
            anyhow::ensure!(
                logs["payload"]["total"] == 1 && logs["payload"]["data"][0]["path"] == path
            );
            Ok(())
        })
        .await
    }
}
