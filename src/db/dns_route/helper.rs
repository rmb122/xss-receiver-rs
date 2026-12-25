use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};

use crate::db::{
    dns_route::model::{DnsRoute, NewDnsRoute},
    schema::dns_route,
};

pub async fn get_all_dns_routes(conn: &mut AsyncPgConnection) -> anyhow::Result<Vec<DnsRoute>> {
    Ok(dns_route::table
        .select(DnsRoute::as_select())
        .order(dns_route::id.asc())
        .get_results(conn)
        .await?)
}

pub async fn create_dns_route(
    conn: &mut AsyncPgConnection,
    route: &NewDnsRoute,
) -> anyhow::Result<DnsRoute> {
    Ok(diesel::insert_into(dns_route::table)
        .values(route)
        .returning(DnsRoute::as_returning())
        .get_result(conn)
        .await?)
}

pub async fn delete_dns_route(conn: &mut AsyncPgConnection, id: i32) -> anyhow::Result<()> {
    let count = diesel::delete(dns_route::table.find(id))
        .execute(conn)
        .await?;
    anyhow::ensure!(count > 0, "dns route not found");
    Ok(())
}

pub async fn update_dns_route(
    conn: &mut AsyncPgConnection,
    id: i32,
    route: &NewDnsRoute,
) -> anyhow::Result<DnsRoute> {
    diesel::update(dns_route::table.find(id))
        .set(route)
        .returning(DnsRoute::as_returning())
        .get_result(conn)
        .await
        .optional()?
        .ok_or_else(|| anyhow::anyhow!("dns route not found"))
}
