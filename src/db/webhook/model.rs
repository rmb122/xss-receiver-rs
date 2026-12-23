use chrono::{DateTime, Utc};
use diesel::{AsExpression, deserialize::FromSqlRow, prelude::*, sql_types::SmallInt};
use diesel_enum::DbEnum;
use serde::{Deserialize, Serialize};

use crate::db::{EnumNotFoundError, schema::webhook};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    FromSqlRow,
    DbEnum,
    AsExpression,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[diesel(sql_type = SmallInt)]
#[diesel_enum(error_fn = EnumNotFoundError::not_found)]
#[diesel_enum(error_type = EnumNotFoundError)]
#[serde(rename_all = "UPPERCASE")]
pub enum Protocol {
    Http,
    Dns,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    FromSqlRow,
    DbEnum,
    AsExpression,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[diesel(sql_type = SmallInt)]
#[diesel_enum(error_fn = EnumNotFoundError::not_found)]
#[diesel_enum(error_type = EnumNotFoundError)]
#[serde(rename_all = "UPPERCASE")]
pub enum WebhookHandlerKind {
    Static,
    Script,
}

#[derive(Queryable, Selectable, Serialize, utoipa::ToSchema)]
#[diesel(table_name = webhook)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct WebhookInfo {
    pub id: String,
    pub protocol: Protocol,
    pub handler_kind: WebhookHandlerKind,
    /// Script timeout in milliseconds. Zero uses the server default.
    pub timeout: i32,
    pub content_type: Option<String>,
    pub create_time: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = webhook)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Webhook {
    #[diesel(embed)]
    pub info: WebhookInfo,
    pub handler: String,
}
