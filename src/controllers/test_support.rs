use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Request, StatusCode, header},
};
use diesel_async::{AsyncConnection, AsyncPgConnection, SimpleAsyncConnection};
use serde_json::Value;
use tower::ServiceExt;

use super::{Context, auth::LoggedUser};
use crate::db::{self, user::helper as users};

pub(super) async fn with_database(
    exercise: impl AsyncFnOnce(Context) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let database_url = std::env::var("TEST_DATABASE_URL")?;
    let schema = format!(
        "api_test_{}",
        hex::encode(crate::utils::random::get_random_bytes(8))
    );
    let storage_path = std::env::temp_dir().join(&schema);
    let mut admin = AsyncPgConnection::establish(&database_url).await?;
    admin
        .batch_execute(&format!("CREATE SCHEMA {schema}"))
        .await?;

    let result = async {
        let mut url = url::Url::parse(&database_url)?;
        url.query_pairs_mut()
            .append_pair("options", &format!("-csearch_path={schema}"));
        let pool = db::establish_db_connection(url.as_str()).await?;
        db::run_migrations(&pool).await?;
        users::create_init_admin_user(&pool).await?;
        let mut config = crate::startup_config::parse(include_str!("../../config_example.toml"))?;
        config.system.storage_path = storage_path.to_string_lossy().into_owned();
        config.http_server.admin_prefix = "/test-admin/".into();
        config.ip2region.ipv4_db.clear();
        config.ip2region.ipv6_db.clear();
        exercise(Context::new(&config, pool).await?).await
    }
    .await;

    admin
        .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .await?;
    if storage_path.exists() {
        std::fs::remove_dir_all(storage_path)?;
    }
    result
}

pub(super) fn request(method: &str, path: &str, token: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(format!("/test-admin/api{path}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .extension(ConnectInfo(
            "127.0.0.1:12345".parse::<std::net::SocketAddr>().unwrap(),
        ))
        .body(Body::from(body.to_string()))
        .unwrap()
}

pub(super) async fn call(app: &Router, request: Request<Body>) -> anyhow::Result<Value> {
    let response = app.clone().oneshot(request).await?;
    anyhow::ensure!(response.status() == StatusCode::OK);
    Ok(serde_json::from_slice(
        &to_bytes(response.into_body(), 1024 * 1024).await?,
    )?)
}

pub(super) fn jwt(ctx: &Context, id: i32, username: &str) -> anyhow::Result<String> {
    ctx.jwt_manager.encode_token(LoggedUser {
        id,
        username: username.into(),
    })
}
