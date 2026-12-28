use axum::{Json, extract::State};
use serde::Deserialize;

use super::{AppError, Context, auth::AuthenticatedUser, route::RouteInput};
use crate::{
    db::dns_route::{
        helper,
        model::{DnsRoute, NewDnsRoute},
    },
    dispatcher::{self, DnsDispatcher},
    utils::response::Response,
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DeleteDnsRouteRequest {
    route_id: i32,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateDnsRouteRequest {
    route_id: i32,
    #[serde(flatten)]
    route: RouteInput,
}

async fn compile_routes(
    conn: &mut diesel_async::AsyncPgConnection,
    ctx: &Context,
    id: Option<i32>,
    replacement: Option<&NewDnsRoute>,
) -> anyhow::Result<DnsDispatcher> {
    let routes = helper::get_all_dns_routes(conn).await?;
    // Preserve priority tie-breaking: keep stored rows in ID order and append the change.
    let routes = routes
        .into_iter()
        .filter(|row| Some(row.id) != id)
        .map(NewDnsRoute::from)
        .collect::<Vec<_>>();
    DnsDispatcher::new(
        routes
            .iter()
            .chain(replacement)
            .map(|route| {
                dispatcher::DnsRoute::transform(
                    route,
                    &ctx.storage,
                    &ctx.config.script,
                    ctx.script_cache.clone(),
                    ctx.script_http_client.clone(),
                )
            })
            .collect::<anyhow::Result<Vec<_>>>()?,
    )
    .map_err(|err| anyhow::anyhow!("compile new dns dispatcher failed: {:?}", err))
}

async fn save_route(
    ctx: &Context,
    id: Option<i32>,
    input: RouteInput,
) -> Result<Response<DnsRoute>, AppError> {
    let route = NewDnsRoute {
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

    let _guard = ctx.dns_route_update_lock.lock().await;
    let mut conn = ctx.db_conn().await?;
    let dispatcher = compile_routes(&mut conn, ctx, id, Some(&route)).await?;
    let saved = match id {
        Some(id) => helper::update_dns_route(&mut conn, id, &route).await?,
        None => helper::create_dns_route(&mut conn, &route).await?,
    };
    *ctx.dns_dispatcher.write().expect("lock poisoned") = dispatcher;
    Ok(Response::ok().payload(saved))
}

/// 创建 DNS 路由
#[utoipa::path(post, path = "/", responses((status = OK, body = Response<DnsRoute>)))]
pub async fn create_dns_route(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Json(request): Json<RouteInput>,
) -> Result<Response<DnsRoute>, AppError> {
    save_route(&ctx, None, request).await
}

/// 更新 DNS 路由
#[utoipa::path(patch, path = "/", responses((status = OK, body = Response<DnsRoute>)))]
pub async fn update_dns_route(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Json(request): Json<UpdateDnsRouteRequest>,
) -> Result<Response<DnsRoute>, AppError> {
    save_route(&ctx, Some(request.route_id), request.route).await
}

/// 删除 DNS 路由
#[utoipa::path(delete, path = "/", responses((status = OK, body = Response<bool>)))]
pub async fn delete_dns_route(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
    Json(request): Json<DeleteDnsRouteRequest>,
) -> Result<Response<bool>, AppError> {
    let _guard = ctx.dns_route_update_lock.lock().await;
    let mut conn = ctx.db_conn().await?;
    let id = request.route_id;
    let dispatcher = compile_routes(&mut conn, &ctx, Some(id), None).await?;
    helper::delete_dns_route(&mut conn, id).await?;
    *ctx.dns_dispatcher.write().expect("lock poisoned") = dispatcher;
    Ok(Response::ok().payload(true))
}

/// 获取 DNS 路由列表
#[utoipa::path(get, path = "/", responses((status = OK, body = Response<Vec<DnsRoute>>)))]
pub async fn get_dns_routes(
    State(ctx): State<Context>,
    _user: AuthenticatedUser,
) -> Result<Response<Vec<DnsRoute>>, AppError> {
    let mut conn = ctx.db_conn().await?;
    Ok(Response::ok().payload(helper::get_all_dns_routes(&mut conn).await?))
}
