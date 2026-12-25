use std::time::Duration;

use anyhow::ensure;
use chrono::{TimeDelta, Utc};
use hickory_proto::rr::Name;
use serde::{Deserialize, Deserializer};
use url::Url;

#[derive(Clone, Deserialize)]
pub struct StartupConfig {
    pub system: System,
    pub ip2region: Ip2Region,
    pub http_server: HttpServer,
    pub dns_server: DnsServer,
    #[serde(default)]
    pub webhook: Webhook,
    #[serde(default)]
    pub script: Script,
}

#[derive(Clone, Deserialize)]
pub struct System {
    pub db_url: String,
    pub storage_path: String,
}

#[derive(Clone, Deserialize)]
pub struct HttpServer {
    pub listen: String,
    #[serde(default, deserialize_with = "parse_public_url")]
    pub public_url: Option<Url>,
    pub openapi: bool,
    pub jwt_secret: String,
    pub jwt_expire_time: i64,
    pub real_addr_header: String,
    pub admin_prefix: String,
    pub max_body_size: i64,
}

impl HttpServer {
    pub fn public_admin_path(&self) -> String {
        let prefix = self
            .public_url
            .as_ref()
            .map_or("", |url| url.path().trim_end_matches('/'));
        format!("{prefix}{}", self.admin_prefix)
    }

    pub fn normalized_public_url(&self) -> Option<&str> {
        self.public_url
            .as_ref()
            .map(|url| url.as_str().trim_end_matches('/'))
    }
}

fn parse_public_url<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Url>, D::Error> {
    let value = String::deserialize(deserializer)?;
    if value.is_empty() {
        return Ok(None);
    }
    Url::parse(&value)
        .map(Some)
        .map_err(serde::de::Error::custom)
}

#[derive(Clone, Deserialize)]
pub struct DnsServer {
    pub listen: String,
    #[serde(default, deserialize_with = "parse_public_domain")]
    pub public_domain: Option<Name>,
}

impl DnsServer {
    pub fn enabled(&self) -> bool {
        !self.listen.is_empty()
    }

    pub fn active_domain(&self) -> Option<&Name> {
        self.public_domain.as_ref().filter(|_| self.enabled())
    }
}

fn parse_public_domain<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Name>, D::Error> {
    let value = String::deserialize(deserializer)?;
    if value.is_empty() {
        return Ok(None);
    }
    let domain = Name::from_ascii(value.trim_end_matches('.')).map_err(serde::de::Error::custom)?;
    Ok(Some(domain.to_lowercase()))
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct Webhook {
    pub default_ttl: i64,
    pub max_ttl: i64,
}

impl Default for Webhook {
    fn default() -> Self {
        Self {
            default_ttl: 86400,
            max_ttl: 259200,
        }
    }
}

impl Webhook {
    fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            self.default_ttl > 0 && self.default_ttl <= self.max_ttl,
            "webhook.default_ttl must be positive and at most webhook.max_ttl"
        );
        ensure!(
            TimeDelta::try_seconds(self.max_ttl)
                .and_then(|ttl| Utc::now().checked_add_signed(ttl))
                .is_some(),
            "webhook.max_ttl is too large"
        );
        Ok(())
    }

    pub fn ttl(&self, requested: Option<i64>) -> anyhow::Result<TimeDelta> {
        let ttl = requested.unwrap_or(self.default_ttl);
        ensure!(
            (1..=self.max_ttl).contains(&ttl),
            "ttl must be between 1 and {} seconds",
            self.max_ttl
        );
        Ok(TimeDelta::seconds(ttl))
    }
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct Script {
    pub default_timeout: i32,
    pub max_timeout: i32,
    pub cache: ScriptCache,
    pub http: ScriptHttp,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            default_timeout: 8_000,
            max_timeout: 30_000,
            cache: ScriptCache::default(),
            http: ScriptHttp::default(),
        }
    }
}

impl Script {
    pub fn timeout_for_storage(&self, requested: Option<i32>) -> anyhow::Result<i32> {
        // Only an omitted timeout stores the marker that follows the server default.
        let Some(timeout) = requested else {
            return Ok(0);
        };
        ensure!(
            (1..=self.max_timeout).contains(&timeout),
            "timeout must be between 1 and {} milliseconds",
            self.max_timeout
        );
        Ok(timeout)
    }

    pub fn execution_timeout(&self, timeout: i32) -> Duration {
        // The administrator may lower the limit after a handler has been saved.
        let millis = if timeout > 0 {
            timeout.min(self.max_timeout)
        } else {
            self.default_timeout
        };
        Duration::from_millis(millis as u64)
    }
}

#[derive(Clone, Deserialize)]
pub struct Ip2Region {
    pub ipv4_db: String,
    pub ipv6_db: String,
}

#[derive(Clone, Deserialize)]
pub struct ScriptCache {
    #[serde(default = "default_script_cache_max_entries")]
    pub max_entries: u64,
    #[serde(default = "default_script_cache_max_entry_size")]
    pub max_entry_size: u64,
    #[serde(default = "default_script_cache_max_ttl")]
    pub max_ttl: u64,
}

impl Default for ScriptCache {
    fn default() -> Self {
        Self {
            max_entries: default_script_cache_max_entries(),
            max_entry_size: default_script_cache_max_entry_size(),
            max_ttl: default_script_cache_max_ttl(),
        }
    }
}

#[derive(Clone, Deserialize)]
pub struct ScriptHttp {
    #[serde(default)]
    pub allow_private_network: bool,
    #[serde(default = "default_script_http_timeout")]
    pub timeout: u64,
    #[serde(default = "default_script_http_max_response_size")]
    pub max_response_size: u64,
    #[serde(default = "default_script_http_max_redirects")]
    pub max_redirects: usize,
}

impl Default for ScriptHttp {
    fn default() -> Self {
        Self {
            allow_private_network: false,
            timeout: default_script_http_timeout(),
            max_response_size: default_script_http_max_response_size(),
            max_redirects: default_script_http_max_redirects(),
        }
    }
}

fn default_script_cache_max_entries() -> u64 {
    1024
}

fn default_script_cache_max_entry_size() -> u64 {
    65535
}

fn default_script_cache_max_ttl() -> u64 {
    3600
}

fn default_script_http_timeout() -> u64 {
    16_000
}

fn default_script_http_max_response_size() -> u64 {
    8 * 1024 * 1024
}

fn default_script_http_max_redirects() -> usize {
    8
}

pub fn parse(cfg: &str) -> anyhow::Result<StartupConfig> {
    let cfg: StartupConfig = toml::from_str(cfg)?;
    ensure!(
        !cfg.system.storage_path.is_empty(),
        "system.storage_path must not be empty"
    );
    if let Some(url) = &cfg.http_server.public_url {
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "http_server.public_url must be an HTTP or HTTPS URL without credentials, query or fragment"
        );
    }
    if let Some(domain) = &cfg.dns_server.public_domain {
        ensure!(
            domain.iter().next().is_some() && domain.prepend_label("0000000000000000").is_ok(),
            "invalid dns_server.public_domain"
        );
    }
    cfg.webhook.validate()?;
    ensure!(
        cfg.script.default_timeout > 0 && cfg.script.default_timeout <= cfg.script.max_timeout,
        "script.default_timeout must be positive and at most script.max_timeout"
    );
    if cfg.script.cache.max_entries == 0 {
        return Err(anyhow::anyhow!(
            "script.cache.max_entries must be greater than 0"
        ));
    }
    if cfg.script.cache.max_entry_size == 0 {
        return Err(anyhow::anyhow!(
            "script.cache.max_entry_size must be greater than 0"
        ));
    }
    if cfg.script.cache.max_ttl == 0 {
        return Err(anyhow::anyhow!(
            "script.cache.max_ttl must be greater than 0"
        ));
    }
    if cfg.script.http.timeout == 0 {
        return Err(anyhow::anyhow!(
            "script.http.timeout must be greater than 0"
        ));
    }
    if cfg.script.http.max_response_size == 0 {
        return Err(anyhow::anyhow!(
            "script.http.max_response_size must be greater than 0"
        ));
    }
    return Ok(cfg);
}

#[cfg(test)]
mod tests {
    use super::parse;

    const CONFIG_PREFIX: &str = r#"
[system]
db_url = "postgres://localhost/test"
storage_path = "/tmp"

[http_server]
listen = "127.0.0.1:8000"
public_url = "https://example.org/admin/abc/"
openapi = false
jwt_secret = "test"
jwt_expire_time = 60
real_addr_header = ""
admin_prefix = "/admin"
max_body_size = 1024

[dns_server]
listen = ""
public_domain = "XN--FSQU00A.Example."

[ip2region]
ipv4_db = ""
ipv6_db = ""
"#;

    #[test]
    fn script_configuration_uses_nested_tables() {
        let config = parse(&format!(
            r#"{CONFIG_PREFIX}
[script.cache]
max_entries = 10
max_entry_size = 20
max_ttl = 30

[script.http]
allow_private_network = true
timeout = 1234
max_response_size = 5678
max_redirects = 2
"#
        ))
        .unwrap();

        assert_eq!(config.script.cache.max_entries, 10);
        assert_eq!(config.script.cache.max_entry_size, 20);
        assert_eq!(config.script.cache.max_ttl, 30);
        assert!(config.script.http.allow_private_network);
        assert_eq!(config.script.http.timeout, 1234);
        assert_eq!(config.script.http.max_response_size, 5678);
        assert_eq!(config.script.http.max_redirects, 2);
    }

    #[test]
    fn script_configuration_has_defaults() {
        let config = parse(CONFIG_PREFIX).unwrap();
        assert_eq!(config.script.cache.max_entries, 1024);
        assert_eq!(config.script.http.timeout, 16_000);
        assert_eq!(config.script.http.max_response_size, 8 * 1024 * 1024);
        assert_eq!(config.script.http.max_redirects, 8);
        assert!(!config.script.http.allow_private_network);
    }

    #[test]
    fn script_timeouts_follow_the_current_limits() {
        let config = parse(&format!(
            "{CONFIG_PREFIX}\n[script]\ndefault_timeout = 100\nmax_timeout = 500"
        ))
        .unwrap();
        let mut script = config.script;
        let inherited = script.timeout_for_storage(None).unwrap();
        assert_eq!(script.execution_timeout(inherited).as_millis(), 100);
        assert!(script.timeout_for_storage(Some(0)).is_err());
        assert!(script.timeout_for_storage(Some(-1)).is_err());
        let custom = script.timeout_for_storage(Some(500)).unwrap();
        assert_eq!(script.execution_timeout(custom).as_millis(), 500);

        script.default_timeout = 150;
        script.max_timeout = 250;
        assert!(script.timeout_for_storage(Some(500)).is_err());
        assert_eq!(script.execution_timeout(inherited).as_millis(), 150);
        assert_eq!(script.execution_timeout(custom).as_millis(), 250);
    }

    #[test]
    fn rejects_zero_http_limits() {
        let error = parse(&format!(
            r#"{CONFIG_PREFIX}
[script.http]
timeout = 0
"#
        ))
        .err()
        .unwrap();
        assert!(error.to_string().contains("script.http.timeout"));
    }

    #[test]
    fn webhook_limits_apply_to_default_and_requested_lifetimes() {
        let config = parse(&format!(
            "{CONFIG_PREFIX}\n[webhook]\ndefault_ttl = 10\nmax_ttl = 20"
        ))
        .unwrap();
        let limits = config.webhook;
        assert_eq!(limits.ttl(None).unwrap().num_seconds(), 10);
        assert!(limits.ttl(Some(20)).is_ok());
        assert!(limits.ttl(Some(21)).is_err());
        assert!(limits.ttl(Some(0)).is_err());
        assert!(
            parse(&format!(
                "{CONFIG_PREFIX}\n[webhook]\ndefault_ttl = 20\nmax_ttl = 10"
            ))
            .is_err()
        );
    }

    #[test]
    fn server_addresses_allow_a_proxy_prefix_and_normalize_the_public_domain() {
        let config = parse(CONFIG_PREFIX).unwrap();
        assert_eq!(config.http_server.public_admin_path(), "/admin/abc/admin");
        assert_eq!(
            config.dns_server.public_domain.unwrap().to_ascii(),
            "xn--fsqu00a.example"
        );
    }

    #[test]
    fn bundled_configuration_examples_are_valid() {
        parse(include_str!("../config_example.toml")).unwrap();
        parse(include_str!("../docker/config.toml")).unwrap();
    }
}
