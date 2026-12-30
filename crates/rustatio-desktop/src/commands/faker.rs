use rustatio_core::validation;
use rustatio_core::{
    FakerConfig, FakerState, FakerStats, RatioFaker, RatioFakerHandle, TorrentInfo,
};
use rustatio_watch::InstanceSource;
use std::sync::Arc;
use tauri::{AppHandle, State};

use crate::logging::log_and_emit;
use crate::state::{AppState, FakerInstance};

fn instance_label(state: &AppState, instance_id: u32, fallback: Option<&str>) -> String {
    state
        .fakers
        .try_read()
        .ok()
        .and_then(|fakers| fakers.get(&instance_id).map(|i| i.summary.name.clone()))
        .filter(|name| !name.is_empty())
        .or_else(|| fallback.map(std::string::ToString::to_string))
        .unwrap_or_else(|| instance_id.to_string())
}

#[tauri::command]
pub async fn start_faker(
    instance_id: u32,
    torrent: TorrentInfo,
    config: FakerConfig,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    validation::validate_rate(config.upload_rate, "upload_rate").map_err(|e| format!("{e}"))?;
    validation::validate_rate(config.download_rate, "download_rate").map_err(|e| format!("{e}"))?;
    validation::validate_port(config.port).map_err(|e| format!("{e}"))?;
    validation::validate_percentage(config.completion_percent, "completion_percent")
        .map_err(|e| format!("{e}"))?;

    if config.randomize_rates {
        validation::validate_percentage(config.random_range_percent, "random_range_percent")
            .map_err(|e| format!("{e}"))?;
    }

    if config.randomize_ratio {
        validation::validate_percentage(
            config.random_ratio_range_percent,
            "random_ratio_range_percent",
        )
        .map_err(|e| format!("{e}"))?;
    }

    log_and_emit!(&app, instance_id, info, "Starting faker for torrent: {}", torrent.name);
    log_and_emit!(
        &app,
        instance_id,
        info,
        "Upload: {} KB/s, Download: {} KB/s",
        config.upload_rate,
        config.download_rate
    );

    let torrent_info_hash = torrent.info_hash;

    let label = instance_label(&state, instance_id, Some(&torrent.name));
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {

        // Check if instance already exists (restarting) - preserve cumulative stats
        let mut config_with_cumulative = config.clone();
        let (existing_tags, created_at, existing_source) = {
            let fakers = state.fakers.read().await;
            if let Some(existing) = fakers.get(&instance_id) {
                if existing.torrent.info_hash == torrent_info_hash {
                    // The initial upload asked for is taken until something is sent, as on the
                    // server: the instance was created with nothing sent when its torrent was
                    // loaded, and the value of the form was lost at the first start
                    if !crate::state::nothing_sent(
                        existing.cumulative_uploaded,
                        existing.config.initial_uploaded,
                    ) {
                        config_with_cumulative.initial_uploaded = existing.cumulative_uploaded;
                    }
                    config_with_cumulative.initial_downloaded = existing.cumulative_downloaded;
                    // The times of the earlier sessions of this torrent go on, those that ran
                    // without the page of the instance (grid, daemon) included
                    let stats = existing.faker.stats_snapshot();
                    config_with_cumulative.initial_elapsed_secs = config_with_cumulative
                        .initial_elapsed_secs
                        .max(stats.elapsed_time.as_secs());
                    config_with_cumulative.initial_seeding_secs = config_with_cumulative
                        .initial_seeding_secs
                        .max(stats.seeding_time.as_secs());
                    log_and_emit!(
                        &app,
                        instance_id,
                        info,
                        "Same torrent detected - continuing with cumulative stats: uploaded={} bytes, downloaded={} bytes, completion={:.1}%",
                        existing.cumulative_uploaded,
                        existing.cumulative_downloaded,
                        config_with_cumulative.completion_percent
                    );
                    (existing.tags.clone(), existing.created_at, existing.source)
                } else {
                    log_and_emit!(
                        &app,
                        instance_id,
                        info,
                        "Different torrent detected - resetting cumulative stats (was: {}, now: {})",
                        existing.torrent.name,
                        torrent.name
                    );
                    (existing.tags.clone(), existing.created_at, InstanceSource::Manual)
                }
            } else {
                (vec![], crate::state::now_secs(), InstanceSource::Manual)
            }
        };

        let cumulative_uploaded = config_with_cumulative.initial_uploaded;
        let cumulative_downloaded = config_with_cumulative.initial_downloaded;

        let torrent_arc = Arc::new(torrent.without_files());
        let summary_arc = Arc::new(torrent_arc.summary());

        let faker = RatioFaker::new(
            Arc::clone(&torrent_arc),
            config_with_cumulative,
            Some(state.http_client().await),
        )
        .map_err(|e| {
            let error_msg = format!("Failed to create faker: {e}");
            log_and_emit!(&app, instance_id, error, "{}", error_msg);
            error_msg
        })?;

        // Registered before the announce: a stop or delete received while it is pending must
        // reach this session
        let faker = Arc::new(RatioFakerHandle::new(faker));
        let mut fakers = state.fakers.write().await;
        let replaced = fakers.insert(
            instance_id,
            FakerInstance {
                faker: Arc::clone(&faker),
                torrent: torrent_arc,
                summary: summary_arc,
                config,
                cumulative_uploaded,
                cumulative_downloaded,
                tags: existing_tags,
                created_at,
                source: existing_source,
            },
        );
        drop(fakers);

        // Started again while it ran, or with another torrent: the tracker is told that the
        // previous session, another peer for it, stops. Not waited for: a stop asked meanwhile
        // must reach the new session. Nothing is sent for one not running.
        if let Some(replaced) = replaced {
            tokio::spawn(rustatio_core::logger::with_current_instance(async move {
                replaced.faker.stop().await
            }));
        }

        // HTTP happens here — no HashMap lock held
        faker.start().await.map_err(|e| {
            let error_msg = format!("Failed to start faker: {e}");
            log_and_emit!(&app, instance_id, error, "{}", error_msg);
            error_msg
        })?;

        state.refresh_peer_listener_port().await;

        log_and_emit!(&app, instance_id, info, "Faker started successfully");
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn stop_faker(
    instance_id: u32,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    log_and_emit!(&app, instance_id, info, "Stopping faker");
    let label = instance_label(&state, instance_id, None);
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {
        // Clone the Arc under read lock, then drop the HashMap lock
        let faker = {
            let fakers = state.fakers.read().await;
            let instance = fakers
                .get(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;
            Arc::clone(&instance.faker)
        };

        // HTTP happens here (announce Stopped) — only this instance is locked. The totals are
        // read once stopped: before, they could miss a pending update.
        let final_stats = faker.stop_with_totals().await.map_err(|e| {
            let error_msg = format!("Failed to stop faker: {e}");
            log_and_emit!(&app, instance_id, error, "{}", error_msg);
            error_msg
        })?;

        // Brief write lock to update cumulative stats
        {
            let mut fakers = state.fakers.write().await;
            if let Some(instance) = fakers.get_mut(&instance_id) {
                instance.cumulative_uploaded = final_stats.uploaded;
                instance.cumulative_downloaded = final_stats.downloaded;
                instance.config.completion_percent = final_stats.torrent_completion;
            }
        }

        state.refresh_peer_listener_port().await;

        log_and_emit!(
            &app,
            instance_id,
            info,
            "Faker stopped successfully - Cumulative: uploaded={} bytes, downloaded={} bytes",
            final_stats.uploaded,
            final_stats.downloaded
        );

        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn update_faker(
    instance_id: u32,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let label = instance_label(&state, instance_id, None);
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {
        let faker = {
            let fakers = state.fakers.read().await;
            let instance = fakers
                .get(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;
            Arc::clone(&instance.faker)
        };
        let running = faker.state() == FakerState::Running;
        faker.update().await.map_err(|e| format!("Failed to update faker: {e}"))?;
        // The limit reached by this update: the scheduler only looks at the running ones
        if running {
            crate::scheduler::delete_if_over(&state, &app, instance_id, &faker).await;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn update_stats_only(
    instance_id: u32,
    state: State<'_, AppState>,
) -> Result<FakerStats, String> {
    let label = instance_label(&state, instance_id, None);
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {
        let faker = {
            let fakers = state.fakers.read().await;
            let instance = fakers
                .get(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;
            Arc::clone(&instance.faker)
        };

        faker.update_stats_only().await.map_err(|e| format!("Failed to update stats: {e}"))?;

        let stats = faker.stats_snapshot();
        Ok(stats)
    })
    .await
}

#[tauri::command]
pub async fn get_stats(instance_id: u32, state: State<'_, AppState>) -> Result<FakerStats, String> {
    let faker = {
        let fakers = state.fakers.read().await;
        let instance =
            fakers.get(&instance_id).ok_or_else(|| format!("Instance {instance_id} not found"))?;
        Arc::clone(&instance.faker)
    };

    let stats = faker.stats_snapshot();
    Ok(stats)
}

#[tauri::command]
pub async fn scrape_tracker(
    instance_id: u32,
    state: State<'_, AppState>,
) -> Result<(i64, i64, i64), String> {
    let label = instance_label(&state, instance_id, None);
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {
        let faker = {
            let fakers = state.fakers.read().await;
            let instance = fakers
                .get(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;
            Arc::clone(&instance.faker)
        };

        let scrape = faker.scrape().await.map_err(|e| format!("Failed to scrape: {e}"))?;

        Ok((scrape.complete, scrape.incomplete, scrape.downloaded))
    })
    .await
}

#[tauri::command]
pub async fn pause_faker(
    instance_id: u32,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    log_and_emit!(&app, instance_id, info, "Pausing faker");
    let label = instance_label(&state, instance_id, None);
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {
        let faker = {
            let fakers = state.fakers.read().await;
            let instance = fakers
                .get(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;
            Arc::clone(&instance.faker)
        };

        faker.pause_active().await.map_err(|e| format!("Failed to pause faker: {e}"))?;

        state.refresh_peer_listener_port().await;

        log_and_emit!(&app, instance_id, info, "Faker paused successfully");
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn resume_faker(
    instance_id: u32,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    log_and_emit!(&app, instance_id, info, "Resuming faker");
    let label = instance_label(&state, instance_id, None);
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {
        let faker = {
            let fakers = state.fakers.read().await;
            let instance = fakers
                .get(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;
            Arc::clone(&instance.faker)
        };

        faker.resume_paused().await.map_err(|e| format!("Failed to resume faker: {e}"))?;

        state.refresh_peer_listener_port().await;

        log_and_emit!(&app, instance_id, info, "Faker resumed successfully");
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn recover_tracker_faker(
    instance_id: u32,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<FakerStats, String> {
    log_and_emit!(&app, instance_id, info, "Retrying tracker after temporary failure");
    let label = instance_label(&state, instance_id, None);
    rustatio_core::logger::with_instance(&instance_id.to_string(), label, async {
        let faker = {
            let fakers = state.fakers.read().await;
            let instance = fakers
                .get(&instance_id)
                .ok_or_else(|| format!("Instance {instance_id} not found"))?;
            Arc::clone(&instance.faker)
        };

        let stats =
            faker.recover_tracker().await.map_err(|e| format!("Failed to retry tracker: {e}"))?;

        state.refresh_peer_listener_port().await;

        Ok(stats)
    })
    .await
}
