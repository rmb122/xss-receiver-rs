use serde::Deserialize;

use crate::db::route::{HandlerKind, PatternKind};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RouteInput {
    pub pattern_kind: PatternKind,
    pub pattern: String,
    pub priority: i32,
    /// Script timeout in milliseconds. Omit for the server default.
    #[schema(minimum = 1)]
    pub timeout: Option<i32>,
    pub catalog: String,
    pub handler_kind: HandlerKind,
    pub handler: String,
    pub write_log: bool,
    pub comment: String,
}
