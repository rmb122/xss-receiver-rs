use std::time::Duration;

use crate::{controllers::Context, db::webhook::helper::delete_expired};

pub async fn run(ctx: Context) {
    // The first tick is immediate, including after a restart.
    let mut interval = tokio::time::interval(Duration::from_secs(60));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        let db_result = async {
            let mut conn = ctx.db_conn().await?;
            delete_expired(&mut conn).await
        }
        .await;
        if let Err(error) = db_result {
            log::error!("failed to clean expired webhooks: {error}");
        }

        let temp = ctx.storage.temp().clone();
        let ttl = chrono::TimeDelta::seconds(ctx.config.webhook.default_ttl);
        match tokio::task::spawn_blocking(move || temp.cleanup(ttl)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => log::error!("failed to clean temporary files: {error}"),
            Err(error) => log::error!("cleanup task failed: {error}"),
        }
    }
}
