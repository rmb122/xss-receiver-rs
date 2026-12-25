use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::db::log_filter::LogFilter;

#[derive(Deserialize, utoipa::ToSchema, utoipa::IntoParams)]
pub struct LogQuery {
    #[serde(default = "default_page")]
    pub page: i64,
    #[serde(default = "default_page_size")]
    pub page_size: i64,
    /// Filter with =, !=, <, <=, >, >=, &&, ||, !, parentheses and contains(field, "text").
    /// Common fields: id, client_ip, client_port, location, create_time, error_log, webhook_id.
    /// HTTP also supports method, path, raw_query, raw_body, parsed_body_type; DNS supports query_name, query_type, query_class.
    /// Strings use single or double quotes with JSON escapes (including \uXXXX) and \'.
    /// Text supports =, != and case-sensitive contains; integers and times support all comparisons.
    /// raw_body supports =, != and contains using the string's UTF-8 bytes, including \u0000. Equality compares the entire stored body.
    /// Use = null or != null on error_log and webhook_id. Empty filters match all logs.
    pub filter: Option<String>,
    /// IANA timezone, e.g. Asia/Shanghai. Required for filter times without an explicit RFC3339 offset.
    /// Local times accept YYYY-MM-DD (midnight) or YYYY-MM-DD HH:mm:ss with optional fractional seconds; T may replace the space.
    /// Ambiguous or nonexistent local times must use an explicit offset.
    pub timezone: Option<String>,
}

impl LogQuery {
    pub fn filter(&self) -> Result<LogFilter> {
        validate_pagination(self.page, self.page_size)?;
        LogFilter::parse(self.filter.as_deref(), self.timezone.as_deref())
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct PaginatedRequest {
    #[serde(default = "default_page")]
    pub page: i64,
    #[serde(default = "default_page_size")]
    pub page_size: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct LogPage<T> {
    pub data: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

pub fn validate_pagination(page: i64, page_size: i64) -> Result<()> {
    ensure!(page >= 1, "page must be greater than 0");
    ensure!(
        (1..=500).contains(&page_size),
        "page_size must be between 1 and 500"
    );
    ensure!(
        (page - 1).checked_mul(page_size).is_some(),
        "page is too large"
    );
    Ok(())
}

fn default_page() -> i64 {
    1
}

fn default_page_size() -> i64 {
    20
}
