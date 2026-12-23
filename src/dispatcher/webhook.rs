use std::sync::Arc;

use async_trait::async_trait;
use axum::{
    body::Body,
    http::{HeaderMap, HeaderValue, Response, header},
};
use hickory_proto::rr::Name;

use crate::{
    controllers::Context,
    db::webhook::{
        helper,
        model::{Protocol, Webhook, WebhookHandlerKind},
    },
    startup_config::Webhook as WebhookConfig,
    utils::parsed_request::ParsedRequest,
};

use super::{
    DnsRequest, DnsResponse, DnsRoute, HttpRoute,
    dns_route::{DnsRouteHandler, ScriptDnsHandler},
    http_route::{HttpRouteHandler, ScriptHttpHandler},
    script_engine::ScriptSource,
};

fn webhook_id(id: &str) -> Option<&str> {
    (id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit())).then_some(id)
}

fn http_id<'a>(path: &'a str, config: &WebhookConfig) -> Option<&'a str> {
    let prefix = config.http_url.as_ref()?.path().trim_end_matches('/');
    let rest = path.strip_prefix(prefix)?.strip_prefix('/')?;
    webhook_id(rest.split('/').next()?)
}

fn dns_id(name: &Name, config: &WebhookConfig) -> Option<String> {
    let domain = config.dns_domain.as_ref()?;
    if !domain.zone_of(name) {
        return None;
    }
    // A literal dot in a DNS label is not a label separator.
    let label = name.iter().rev().nth(domain.iter().len())?;
    webhook_id(std::str::from_utf8(label).ok()?).map(str::to_ascii_lowercase)
}

impl Context {
    async fn webhook(
        &self,
        protocol: Protocol,
        id: Option<&str>,
    ) -> anyhow::Result<Option<Webhook>> {
        let Some(id) = id else {
            return Ok(None);
        };
        let mut conn = self.db_conn().await?;
        Ok(helper::find(&mut conn, id)
            .await?
            .filter(|hook| hook.info.protocol == protocol))
    }

    pub(crate) async fn resolve_http(&self, path: &str) -> anyhow::Result<Option<Arc<HttpRoute>>> {
        let id = http_id(path, &self.config.webhook);
        let Some(hook) = self.webhook(Protocol::Http, id).await? else {
            return Ok(self
                .http_dispatcher
                .read()
                .expect("lock poisoned")
                .dispatch_key(path));
        };
        let handler: Box<dyn HttpRouteHandler> = match hook.info.handler_kind {
            WebhookHandlerKind::Static => Box::new(TextHandler {
                text: hook.handler,
                content_type: hook
                    .info
                    .content_type
                    .ok_or_else(|| anyhow::anyhow!("missing content_type"))?
                    .parse()?,
            }),
            WebhookHandlerKind::Script => Box::new(ScriptHttpHandler::new(
                ScriptSource::Inline(hook.handler),
                self.config.script.execution_timeout(hook.info.timeout),
                self.storage.user().clone(),
                self.storage.temp().clone(),
                self.script_cache.clone(),
                self.script_http_client.clone(),
            )),
        };
        Ok(Some(Arc::new(HttpRoute {
            pattern: path.to_owned(),
            priority: 0,
            write_log: true,
            webhook_id: Some(hook.info.id),
            handler,
        })))
    }

    pub(crate) async fn resolve_dns(
        &self,
        name: &Name,
        query_name: &str,
    ) -> anyhow::Result<Option<Arc<DnsRoute>>> {
        let id = dns_id(name, &self.config.webhook);
        let Some(hook) = self.webhook(Protocol::Dns, id.as_deref()).await? else {
            return Ok(self
                .dns_dispatcher
                .read()
                .expect("lock poisoned")
                .dispatch_key(query_name));
        };
        let handler: Box<dyn DnsRouteHandler> = match hook.info.handler_kind {
            WebhookHandlerKind::Static => {
                Box::new(serde_json::from_str::<DnsResponse>(&hook.handler)?)
            }
            WebhookHandlerKind::Script => Box::new(ScriptDnsHandler::new(
                ScriptSource::Inline(hook.handler),
                self.config.script.execution_timeout(hook.info.timeout),
                self.storage.user().clone(),
                self.script_cache.clone(),
                self.script_http_client.clone(),
            )),
        };
        Ok(Some(Arc::new(DnsRoute {
            pattern: query_name.to_owned(),
            priority: 0,
            write_log: true,
            webhook_id: Some(hook.info.id),
            handler,
        })))
    }
}

struct TextHandler {
    text: String,
    content_type: HeaderValue,
}

#[async_trait]
impl HttpRouteHandler for TextHandler {
    async fn handle(
        &self,
        _: ParsedRequest,
        mut headers: HeaderMap,
    ) -> anyhow::Result<(serde_json::Value, Response<Body>)> {
        headers.insert(header::CONTENT_TYPE, self.content_type.clone());
        let mut response = Response::new(Body::from(self.text.clone()));
        *response.headers_mut() = headers;
        Ok((serde_json::Value::Null, response))
    }
}

#[async_trait]
impl DnsRouteHandler for DnsResponse {
    async fn handle(
        &self,
        request: DnsRequest,
    ) -> anyhow::Result<(serde_json::Value, Option<DnsResponse>)> {
        Ok((
            serde_json::Value::Null,
            Some(self.filter_for_query(request.query_type)),
        ))
    }
}
