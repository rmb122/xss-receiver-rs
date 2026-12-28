use diesel::prelude::*;
use serde::Serialize;

use crate::db::route::{HandlerKind, PatternKind};

#[derive(Queryable, Selectable, Serialize, utoipa::ToSchema)]
#[diesel(table_name = crate::db::schema::http_route)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct HttpRoute {
    pub id: i32,
    pub pattern_kind: PatternKind,
    pub pattern: String,
    pub priority: i32,
    pub timeout: i32,
    pub catalog: String,
    pub handler_kind: HandlerKind,
    pub handler: String,
    pub write_log: bool,
    pub comment: String,
    pub create_time: chrono::DateTime<chrono::Utc>,
}

#[derive(Insertable, AsChangeset)]
#[diesel(table_name = crate::db::schema::http_route)]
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

impl From<HttpRoute> for NewHttpRoute {
    fn from(route: HttpRoute) -> Self {
        Self {
            pattern_kind: route.pattern_kind,
            pattern: route.pattern,
            priority: route.priority,
            timeout: route.timeout,
            catalog: route.catalog,
            handler_kind: route.handler_kind,
            handler: route.handler,
            write_log: route.write_log,
            comment: route.comment,
        }
    }
}
