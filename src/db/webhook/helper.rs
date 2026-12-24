use chrono::{TimeDelta, Utc};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};

use super::model::{Protocol, Webhook, WebhookHandlerKind, WebhookInfo};
use crate::{db::schema::webhook, utils::random::get_random_bytes};

pub async fn create(
    conn: &mut AsyncPgConnection,
    protocol: Protocol,
    ttl: TimeDelta,
    handler: &str,
    content_type: Option<&str>,
) -> anyhow::Result<WebhookInfo> {
    loop {
        let slug = hex::encode(get_random_bytes(8));
        let now = Utc::now();
        let created = diesel::insert_into(webhook::table)
            .values((
                webhook::slug.eq(slug),
                webhook::protocol.eq(protocol),
                webhook::handler_kind.eq(WebhookHandlerKind::Static),
                webhook::handler.eq(handler),
                webhook::content_type.eq(content_type),
                webhook::create_time.eq(now),
                webhook::expires_at.eq(now + ttl),
            ))
            .on_conflict(webhook::slug)
            .do_nothing()
            .returning(WebhookInfo::as_returning())
            .get_result(conn)
            .await
            .optional()?;
        if let Some(info) = created {
            return Ok(info);
        }
    }
}

pub async fn list(conn: &mut AsyncPgConnection) -> anyhow::Result<Vec<WebhookInfo>> {
    Ok(webhook::table
        .filter(webhook::expires_at.gt(Utc::now()))
        .order(webhook::create_time.desc())
        .select(WebhookInfo::as_select())
        .load(conn)
        .await?)
}

pub async fn find(conn: &mut AsyncPgConnection, id: i32) -> anyhow::Result<Option<Webhook>> {
    Ok(webhook::table
        .find(id)
        .filter(webhook::expires_at.gt(Utc::now()))
        .select(Webhook::as_select())
        .first(conn)
        .await
        .optional()?)
}

pub async fn find_by_slug(
    conn: &mut AsyncPgConnection,
    slug: &str,
) -> anyhow::Result<Option<Webhook>> {
    Ok(webhook::table
        .filter(webhook::slug.eq(slug))
        .filter(webhook::expires_at.gt(Utc::now()))
        .select(Webhook::as_select())
        .first(conn)
        .await
        .optional()?)
}

pub async fn replace_handler(
    conn: &mut AsyncPgConnection,
    id: i32,
    kind: WebhookHandlerKind,
    handler: &str,
    timeout: i32,
    content_type: Option<&str>,
) -> anyhow::Result<WebhookInfo> {
    Ok(diesel::update(
        webhook::table
            .find(id)
            .filter(webhook::expires_at.gt(Utc::now())),
    )
    .set((
        webhook::handler_kind.eq(kind),
        webhook::handler.eq(handler),
        webhook::timeout.eq(timeout),
        webhook::content_type.eq(content_type),
    ))
    .returning(WebhookInfo::as_returning())
    .get_result(conn)
    .await?)
}

pub async fn delete(conn: &mut AsyncPgConnection, id: i32) -> anyhow::Result<bool> {
    let active = webhook::table
        .find(id)
        .filter(webhook::expires_at.gt(Utc::now()));
    Ok(diesel::delete(active).execute(conn).await? != 0)
}

pub async fn delete_expired(conn: &mut AsyncPgConnection) -> anyhow::Result<usize> {
    Ok(
        diesel::delete(webhook::table.filter(webhook::expires_at.le(Utc::now())))
            .execute(conn)
            .await?,
    )
}
