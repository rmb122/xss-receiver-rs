use axum::{Json, extract::State};
use serde::Deserialize;

use super::{AppError, Context, auth::AuthenticatedUser, route::RouteInput};
use crate::{
    db::http_route::{
        helper,
        model::{HttpRoute, NewHttpRoute},
    },
    dispatcher::{self, HttpDispatcher},
    utils::response::Response,
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DeleteHttpRouteRequest {
    http_route_id: i32,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateHttpRouteRequest {
    http_route_id: i32,
    #[serde(flatten)]
    route: RouteInput,
}

async fn compile_routes(
    conn: &mut diesel_async::AsyncPgConnection,
    ctx: &Context,
    id: Option<i32>,
    replacement: Option<&NewHttpRoute>,
) -> anyhow::Result<HttpDispatcher> {
    let routes = helper::get_all_http_routes(conn).await?;
    // Preserve priority tie-breaking: keep stored rows in ID order and append the change.
    let routes = routes
        .into_iter()
        .filter(|row| Some(row.id) != id)
        .map(NewHttpRoute::from)
        .collect::<Vec<_>>();
    HttpDispatcher::new(
        routes
            .iter()
            .chain(replacement)
            .map(|route| {
                dispatcher::HttpRoute::transform(
                    route,
                    &ctx.storage,
                    &ctx.config.script,
                    ctx.script_cache.clone(),
                    ctx.script_http_client.clone(),
                )
            })
            .collect::<anyhow::Result<Vec<_>>>()?,
    )
    .map_err(|err| anyhow::anyhow!("compile new http dispatcher failed: {:?}", err))
}

async fn save_route(
    ctx: &Context,
    id: Option<i32>,
    input: RouteInput,
) -> Result<Response<HttpRoute>, AppError> {
    let route = NewHttpRoute {
        pattern_kind: input.pattern_kind,
        pattern: input.pattern,
        priority: input.priority,
        timeout: ctx.config.script.timeout_for_storage(input.timeout)?,
        catalog: input.catalog,
        handler_kind: input.handler_kind,
        handler: input.handler,
        write_log: input.write_log,
        comment: input.comment,
    };

    let _guard = ctx.http_route_update_lock.lock().await;
    let mut conn = ctx.db_conn().await?;
    let dispatcher = compile_routes(&mut conn, ctx, id, Some(&route)).await?;
    let saved = match id {
        Some(id) => helper::update_http_route(&mut conn, id, &route).await?,
        None => helper::create_http_route(&mut conn, &route).await?,
    };
    *ctx.http_dispatcher.write().expect("lock poisoned") = dispatcher;
    Ok(Response::ok().payload(saved))
}

/// 创建 HTTP 路由
#[utoipa::path(post, path = "/", responses((status = OK, body = Response<HttpRoute>)))]
pub async fn create_http_route(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Json(request): Json<RouteInput>,
) -> Result<Response<HttpRoute>, AppError> {
    save_route(&ctx, None, request).await
}

/// 更新 HTTP 路由
#[utoipa::path(patch, path = "/", responses((status = OK, body = Response<HttpRoute>)))]
pub async fn update_http_route(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Json(request): Json<UpdateHttpRouteRequest>,
) -> Result<Response<HttpRoute>, AppError> {
    save_route(&ctx, Some(request.http_route_id), request.route).await
}

/// 删除 HTTP 路由
#[utoipa::path(delete, path = "/", responses((status = OK, body = Response<bool>)))]
pub async fn delete_http_route(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Json(request): Json<DeleteHttpRouteRequest>,
) -> Result<Response<bool>, AppError> {
    let _guard = ctx.http_route_update_lock.lock().await;
    let mut conn = ctx.db_conn().await?;
    let id = request.http_route_id;
    let dispatcher = compile_routes(&mut conn, &ctx, Some(id), None).await?;
    helper::delete_http_route(&mut conn, id).await?;
    *ctx.http_dispatcher.write().expect("lock poisoned") = dispatcher;
    Ok(Response::ok().payload(true))
}

/// 获取 HTTP 路由列表
#[utoipa::path(get, path = "/", responses((status = OK, body = Response<Vec<HttpRoute>>)))]
pub async fn get_http_routes(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
) -> Result<Response<Vec<HttpRoute>>, AppError> {
    let mut conn = ctx.db_conn().await?;
    Ok(Response::ok().payload(helper::get_all_http_routes(&mut conn).await?))
}
