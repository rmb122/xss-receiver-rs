use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};

use crate::db::{
    http_route::model::{HttpRoute, NewHttpRoute},
    schema::http_route,
};

pub async fn get_all_http_routes(conn: &mut AsyncPgConnection) -> anyhow::Result<Vec<HttpRoute>> {
    Ok(http_route::table
        .select(HttpRoute::as_select())
        .order(http_route::id.asc())
        .get_results(conn)
        .await?)
}

pub async fn create_http_route(
    conn: &mut AsyncPgConnection,
    route: &NewHttpRoute,
) -> anyhow::Result<HttpRoute> {
    Ok(diesel::insert_into(http_route::table)
        .values(route)
        .returning(HttpRoute::as_returning())
        .get_result(conn)
        .await?)
}

pub async fn delete_http_route(conn: &mut AsyncPgConnection, id: i32) -> anyhow::Result<()> {
    let count = diesel::delete(http_route::table.find(id))
        .execute(conn)
        .await?;
    anyhow::ensure!(count > 0, "http_route not found");
    Ok(())
}

pub async fn update_http_route(
    conn: &mut AsyncPgConnection,
    id: i32,
    route: &NewHttpRoute,
) -> anyhow::Result<HttpRoute> {
    diesel::update(http_route::table.find(id))
        .set(route)
        .returning(HttpRoute::as_returning())
        .get_result(conn)
        .await
        .optional()?
        .ok_or_else(|| anyhow::anyhow!("http_route not found"))
}
