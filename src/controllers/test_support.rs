use std::panic::{AssertUnwindSafe, resume_unwind};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Request, StatusCode, header},
};
use diesel_async::{AsyncConnection, AsyncPgConnection, SimpleAsyncConnection};
use futures::FutureExt;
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
    let storage = tempfile::tempdir()?;
    let mut admin = AsyncPgConnection::establish(&database_url).await?;
    admin
        .batch_execute(&format!("CREATE SCHEMA {schema}"))
        .await?;

    // Keep the cleanup connection outside the test so it survives a panic.
    let result = AssertUnwindSafe(async {
        let mut url = url::Url::parse(&database_url)?;
        url.query_pairs_mut()
            .append_pair("options", &format!("-csearch_path={schema}"));
        let pool = db::establish_db_connection(url.as_str()).await?;
        db::run_migrations(&pool).await?;
        users::create_init_admin_user(&pool).await?;
        let mut config = crate::startup_config::parse(include_str!("../../config_example.toml"))?;
        config.system.storage_path = storage.path().to_string_lossy().into_owned();
        config.http_server.admin_prefix = "/test-admin/".into();
        config.ip2region.ipv4_db.clear();
        config.ip2region.ipv6_db.clear();
        exercise(Context::new(&config, pool).await?).await
    })
    .catch_unwind()
    .await;

    admin
        .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .await?;
    match result {
        Ok(result) => result,
        Err(payload) => resume_unwind(payload),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires PostgreSQL via TEST_DATABASE_URL"]
async fn drops_schema_before_resuming_a_test_panic() -> anyhow::Result<()> {
    use diesel::{dsl::sql, select, sql_types::Bool};
    use diesel_async::RunQueryDsl;

    let mut connection = None;
    let panic = AssertUnwindSafe(with_database(async |ctx| {
        connection = Some(ctx.pool.get_owned().await?);
        panic!("intentional test failure");
    }))
    .catch_unwind()
    .await
    .unwrap_err();
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"intentional test failure")
    );

    // This connection's search path contains only the test schema.
    let mut connection = connection.unwrap();
    let dropped = select(sql::<Bool>("current_schema() IS NULL"))
        .get_result::<bool>(&mut connection)
        .await?;
    assert!(dropped);
    Ok(())
}

pub(super) fn request(method: &str, path: &str, token: &str, body: Value) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("/test-admin/api{path}"))
        .header(header::CONTENT_TYPE, "application/json");
    if !token.is_empty() {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    request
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

pub(super) async fn get_json(app: &Router, path: &str, token: &str) -> anyhow::Result<Value> {
    call(app, request("GET", path, token, Value::Null)).await
}

pub(super) fn jwt(ctx: &Context, id: i32, username: &str) -> anyhow::Result<String> {
    ctx.jwt_manager.encode_token(LoggedUser {
        id,
        username: username.into(),
    })
}
