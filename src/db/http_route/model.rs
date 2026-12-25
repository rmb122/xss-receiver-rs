use diesel::prelude::*;
use serde::Serialize;

use crate::db::route::{HandlerKind, PatternKind};

#[derive(Queryable, Selectable, Serialize, utoipa::ToSchema)]
#[diesel(table_name = crate::db::schema::http_route)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct HttpRoute {
    pub id: i32,
    #[diesel(embed)]
    #[serde(flatten)]
    pub fields: NewHttpRoute,
    pub create_time: chrono::DateTime<chrono::Utc>,
}

#[derive(Queryable, Selectable, Insertable, AsChangeset, Serialize, utoipa::ToSchema)]
#[diesel(table_name = crate::db::schema::http_route)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct NewHttpRoute {
    pub pattern_kind: PatternKind,
    pub pattern: String,
    pub priority: i32,
    pub timeout: i32,
    pub catalog: String,
    pub handler_kind: HandlerKind,
    pub handler: String,
    pub write_log: bool,
    pub comment: String,
}
