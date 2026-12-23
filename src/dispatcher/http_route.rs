use std::time::Duration;

use async_trait::async_trait;
use axum::{
    body::Body,
    http::{HeaderMap, Response},
};
use tokio::task;
use tokio_util::io::ReaderStream;

use crate::db;
use crate::startup_config::Script;
use crate::storage::{Storage, TempStorage, UserStorage};
use crate::utils::parsed_request::ParsedRequest;

use super::DispatchRoute;
use super::{
    ScriptCache, ScriptHttpClient,
    script_engine::{
        ScriptSource, create_module_context, evaluate_module_from_path,
        http_response::ResponseBody, register_http_vars_to_context,
    },
};

#[async_trait]
pub trait HttpRouteHandler: Sync + Send {
    async fn handle(
        &self,
        request: ParsedRequest,
        response_headers: HeaderMap,
    ) -> anyhow::Result<(serde_json::Value, Response<Body>)>;
}

pub struct HttpRoute {
    pub(crate) pattern: String,
    pub(crate) handler: Box<dyn HttpRouteHandler>,
    pub(crate) priority: i32,
    pub(crate) write_log: bool,
    pub(crate) webhook_id: Option<String>,
}

impl HttpRoute {
    pub fn transform(
        value: db::http_route::model::HttpRoute,
        storage: &Storage,
        script: &Script,
        cache: ScriptCache,
        http_client: ScriptHttpClient,
    ) -> anyhow::Result<Self> {
        // 在转换的时候验证是否是有效的路径, 避免路径穿越
        let filename = storage.user().absolute_path(&value.handler)?;

        let pattern = match value.pattern_kind {
            db::http_route::model::PatternKind::PLAIN => {
                format!("^{}$", regex::escape(&value.pattern))
            }
            db::http_route::model::PatternKind::REGEX => value.pattern.clone(),
        };

        let handler: Box<dyn HttpRouteHandler> = match value.handler_kind {
            db::http_route::model::HandlerKind::STATIC => {
                Box::new(StaticHttpHandler::new(filename))
            }
            db::http_route::model::HandlerKind::SCRIPT => Box::new(ScriptHttpHandler::new(
                ScriptSource::File(filename),
                script.execution_timeout(value.timeout),
                storage.user().clone(),
                storage.temp().clone(),
                cache,
                http_client,
            )),
            db::http_route::model::HandlerKind::NONE => Box::new(NoneHttpHandler::new()),
        };

        return Ok(HttpRoute {
            pattern: pattern,
            handler: handler,
            priority: value.priority,
            write_log: value.write_log,
            webhook_id: None,
        });
    }
}

impl DispatchRoute for HttpRoute {
    fn pattern(&self) -> &str {
        &self.pattern
    }

    fn priority(&self) -> i32 {
        self.priority
    }
}

pub struct StaticHttpHandler {
    filename: String,
}

impl StaticHttpHandler {
    pub fn new<T: Into<String>>(filename: T) -> Self {
        return Self {
            filename: filename.into(),
        };
    }
}

#[async_trait]
impl HttpRouteHandler for StaticHttpHandler {
    async fn handle(
        &self,
        _: ParsedRequest,
        response_headers: HeaderMap,
    ) -> anyhow::Result<(serde_json::Value, Response<Body>)> {
        let content_type = mime_guess::from_path(&self.filename).first_or_text_plain();

        let mut response = Response::new(Body::from_stream(ReaderStream::with_capacity(
            tokio::fs::File::open(&self.filename).await?,
            10240, // 1M
        )));
        *response.headers_mut() = response_headers;
        response
            .headers_mut()
            .insert("Content-Type", content_type.to_string().parse()?);
        Ok((serde_json::Value::Null, response))
    }
}

pub struct ScriptHttpHandler {
    source: ScriptSource,
    timeout: Duration,
    user_storage: UserStorage,
    temp_storage: TempStorage,
    cache: ScriptCache,
    http_client: ScriptHttpClient,
}

impl ScriptHttpHandler {
    pub fn new(
        source: ScriptSource,
        timeout: Duration,
        user_storage: UserStorage,
        temp_storage: TempStorage,
        cache: ScriptCache,
        http_client: ScriptHttpClient,
    ) -> Self {
        return Self {
            source,
            timeout,
            user_storage,
            temp_storage,
            cache,
            http_client,
        };
    }
}

pub use super::script_engine::ScriptError;

#[async_trait]
impl HttpRouteHandler for ScriptHttpHandler {
    async fn handle(
        &self,
        request: ParsedRequest,
        response_headers: HeaderMap,
    ) -> anyhow::Result<(serde_json::Value, Response<Body>)> {
        let timeout = self.timeout;
        let user_storage = self.user_storage.clone();
        let temp_storage = self.temp_storage.clone();
        let module_root = user_storage.absolute_path("")?;
        let (script, filename) = self.source.load().await?;
        let cache = self.cache.clone();
        let http_client = self.http_client.clone();

        // Keep JavaScript execution on a blocking worker.
        let (result, response) = task::spawn_blocking(move || {
            // QuickJS stays on this blocking thread while native futures use
            // the server runtime's I/O drivers and timers.
            tokio::runtime::Handle::current().block_on(async {
                let (_runtime, context) = create_module_context(module_root.as_ref()).await?;
                let response = context
                    .with(|ctx| {
                        register_http_vars_to_context(
                            &ctx,
                            &request,
                            response_headers,
                            user_storage,
                            temp_storage,
                            cache,
                            http_client,
                        )
                        .map_err(|error| ScriptError::from_js(&ctx, error))
                    })
                    .await?;
                let result =
                    evaluate_module_from_path(&script, &filename, &context, timeout).await?;
                let response = std::mem::take(&mut *response.borrow_mut());
                Ok::<_, ScriptError>((result, response))
            })
        })
        .await??;

        let builder = Response::builder().status(response.status_code);
        let mut axum_response = match response.body {
            ResponseBody::File(body_file) => {
                builder.body(Body::from_stream(ReaderStream::with_capacity(
                    tokio::fs::File::from_std(body_file),
                    10240, // 1M
                )))?
            }
            ResponseBody::Bytes(bytes) => builder.body(Body::from(bytes))?,
            ResponseBody::Empty => builder.body(Body::empty())?,
        };
        *axum_response.headers_mut() = response.headers;

        Ok((result, axum_response))
    }
}

pub struct NoneHttpHandler {}

impl NoneHttpHandler {
    pub fn new() -> Self {
        return NoneHttpHandler {};
    }
}

#[async_trait]
impl HttpRouteHandler for NoneHttpHandler {
    async fn handle(
        &self,
        _: ParsedRequest,
        response_headers: HeaderMap,
    ) -> anyhow::Result<(serde_json::Value, Response<Body>)> {
        let mut response = Response::builder().status(404).body(Body::empty())?;
        *response.headers_mut() = response_headers;
        Ok((serde_json::Value::Null, response))
    }
}
