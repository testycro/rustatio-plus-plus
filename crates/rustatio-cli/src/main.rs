#![allow(clippy::print_stdout, clippy::print_stderr)]

mod cli;
mod json;
mod network;
mod runner;
mod session;
mod tui;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands};
use json::{format_bytes, ClientsOutput, TorrentInfoOutput};
use runner::RunnerConfig;
use session::Session;

#[tokio::main]
#[allow(clippy::excessive_nesting)]
async fn main() -> Result<()> {
    // Initialize logger for non-JSON mode
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Start {
            torrent,
            client,
            client_version,
            upload_rate,
            download_rate,
            port,
            completion,
            initial_uploaded,
            initial_downloaded,
            stop_ratio,
            stop_uploaded,
            stop_downloaded,
            stop_time,
            idle_when_no_leechers,
            idle_when_no_seeders,
            no_randomize,
            random_range,
            randomize_ratio,
            random_ratio_range,
            post_stop_action,
            progressive,
            target_upload,
            target_download,
            progressive_duration,
            proxy,
            no_proxy,
            trackers,
            tracker_error_action,
            scrape_interval,
            config: config_file,
            json,
            interval,
            resume: _,
            save_session,
            no_save_session,
        } => {
            // Validate torrent file exists
            if !torrent.exists() {
                if json {
                    json::OutputEvent::error(format!(
                        "Torrent file not found: {}",
                        torrent.display()
                    ))
                    .emit();
                } else {
                    eprintln!("Error: Torrent file not found: {}", torrent.display());
                }
                std::process::exit(1);
            }

            // Load config file (if specified) or use defaults
            let app_config = load_config(config_file.as_ref(), json);

            // Resolve the client now that the config (which may define extra clients) is loaded
            let client = client.map_or_else(rustatio_core::ClientType::default, |id| {
                rustatio_core::ClientType::from_id(&id.to_lowercase()).unwrap_or_else(|| {
                    let message = format!(
                        "Unknown client '{id}'. Available clients: {}",
                        rustatio_core::ClientType::all_ids().join(", ")
                    );
                    if json {
                        json::OutputEvent::error(message).emit();
                    } else {
                        eprintln!("Error: {message}");
                    }
                    std::process::exit(1);
                })
            });

            // Load torrent to get info_hash for session lookup
            let torrent_info = runner::load_torrent(&torrent)?;
            let info_hash = torrent_info.info_hash_hex();

            // The saved session of this torrent: its totals, times and completion go on, as in
            // the other versions. The tracker would otherwise be told that a torrent already
            // downloaded has everything left.
            let saved_session = Session::load_for_hash(&info_hash);
            let proxy = proxy_or_exit(proxy, no_proxy, saved_session.as_ref(), json);
            if let (Some(session), false) = (saved_session.as_ref(), json) {
                eprintln!(
                    "Continuing session: {} uploaded, ratio {:.3}",
                    format_bytes(session.uploaded),
                    session.ratio()
                );
            }
            let totals = start_totals(initial_uploaded, initial_downloaded, saved_session.as_ref());

            // The config file only fills what the command line leaves out: a value given
            // explicitly wins, even when it equals the built-in default
            let effective_upload_rate = upload_rate.unwrap_or(app_config.faker.default_upload_rate);
            let effective_download_rate =
                download_rate.unwrap_or(app_config.faker.default_download_rate);
            let effective_port = port.unwrap_or(app_config.client.default_port);

            let config = RunnerConfig {
                torrent_path: torrent,
                client,
                client_version: client_version
                    .or_else(|| app_config.client.default_version.clone()),
                upload_rate: effective_upload_rate,
                download_rate: effective_download_rate,
                port: effective_port,
                // A known torrent goes on where it was (a seeded torrent is not downloaded
                // again), unless the command line says otherwise
                completion: start_completion(completion, saved_session.as_ref()),
                initial_uploaded: totals.uploaded,
                initial_downloaded: totals.downloaded,
                initial_elapsed_secs: totals.elapsed_secs,
                initial_seeding_secs: totals.seeding_secs,
                stop_ratio,
                stop_uploaded,
                stop_downloaded,
                stop_time,
                idle_when_no_leechers,
                idle_when_no_seeders,
                no_randomize,
                random_range,
                randomize_ratio,
                random_ratio_range,
                progressive,
                target_upload,
                target_download,
                progressive_duration,
                post_stop_action,
                json_mode: json,
                stats_interval: interval,
                save_session: save_session && !no_save_session,
                info_hash: info_hash.clone(),
                torrent_name: torrent_info.name.clone(),
                torrent_size: torrent_info.total_size,
                // Absolute: a resume may run from another folder
                config_path: config_file
                    .as_ref()
                    .and_then(|path| path.canonicalize().ok())
                    .map(|path| path.to_string_lossy().into_owned()),
                trackers,
                tracker_error_action,
                scrape_interval,
                proxy,
            };

            if json {
                runner::run_json_mode(config).await?;
            } else {
                tui::run_tui_mode(config).await?;
            }
        }

        Commands::Resume {
            info_hash,
            upload_rate,
            download_rate,
            stop_ratio,
            stop_uploaded,
            proxy,
            no_proxy,
            json,
            interval,
            no_save_session,
        } => {
            // Look up the session
            let Some(session) = Session::load_for_hash(&info_hash) else {
                if json {
                    json::OutputEvent::error(format!("Session not found: {info_hash}")).emit();
                } else {
                    eprintln!("Error: No saved session found for hash: {info_hash}");
                    eprintln!();
                    eprintln!("Run `rustatio sessions` to list available sessions.");
                }
                std::process::exit(1);
            };

            // Check if torrent file still exists
            let torrent_path = std::path::PathBuf::from(&session.torrent_path);
            if !torrent_path.exists() {
                if json {
                    json::OutputEvent::error(format!(
                        "Torrent file no longer exists: {}",
                        session.torrent_path
                    ))
                    .emit();
                } else {
                    eprintln!("Error: Torrent file no longer exists: {}", session.torrent_path);
                    eprintln!();
                    eprintln!(
                        "The session was saved but the torrent file has been moved or deleted."
                    );
                }
                std::process::exit(1);
            }

            let proxy = proxy_or_exit(proxy, no_proxy, Some(&session), json);

            if !json {
                eprintln!(
                    "Resuming session: {} uploaded, ratio {}",
                    format_bytes(session.uploaded),
                    if session.ratio().is_infinite() {
                        "inf".to_string()
                    } else {
                        format!("{:.3}", session.ratio())
                    }
                );
            }

            // Parse client type from session (it may be a client defined in the config file)
            match session.config_path.as_ref().map(std::path::PathBuf::from) {
                Some(path) => {
                    load_config(Some(&path), json);
                }
                None => load_client_definitions(),
            }
            let client = rustatio_core::ClientType::from_id(&session.client.to_lowercase())
                .unwrap_or_default();

            let mut config = RunnerConfig {
                torrent_path,
                client,
                client_version: session.client_version.clone(),
                upload_rate: upload_rate.unwrap_or(session.upload_rate),
                download_rate: download_rate.unwrap_or(session.download_rate),
                port: session.port,
                completion: session.completion_percent,
                initial_uploaded: session.uploaded,
                initial_downloaded: session.downloaded,
                initial_elapsed_secs: session.total_seed_time_secs,
                initial_seeding_secs: session.seeding_secs(),
                stop_ratio: stop_ratio.or(session.stop_at_ratio),
                stop_uploaded: stop_uploaded.or(session.stop_at_uploaded_gb),
                stop_downloaded: None,
                stop_time: None,
                idle_when_no_leechers: false,
                idle_when_no_seeders: false,
                post_stop_action: cli::PostStopActionArg::Idle,
                no_randomize: false,
                random_range: 20.0,
                randomize_ratio: false,
                random_ratio_range: 10.0,
                progressive: false,
                target_upload: None,
                target_download: None,
                progressive_duration: 1.0,
                json_mode: json,
                stats_interval: interval,
                save_session: !no_save_session,
                info_hash: session.info_hash.clone(),
                torrent_name: session.torrent_name.clone(),
                torrent_size: session.torrent_size,
                config_path: session.config_path.clone(),
                trackers: Vec::new(),
                tracker_error_action: cli::TrackerErrorActionArg::Retry,
                scrape_interval: 60,
                proxy,
            };
            // The stop conditions, idling, randomization... of the run that was saved
            config.apply_run_options(&session.options);

            if json {
                runner::run_json_mode(config).await?;
            } else {
                tui::run_tui_mode(config).await?;
            }
        }

        Commands::Info { torrent, json } => {
            if !torrent.exists() {
                if json {
                    json::OutputEvent::error(format!(
                        "Torrent file not found: {}",
                        torrent.display()
                    ))
                    .emit();
                } else {
                    eprintln!("Error: Torrent file not found: {}", torrent.display());
                }
                std::process::exit(1);
            }

            let torrent_info = rustatio_core::TorrentInfo::from_file(&torrent)?;

            if json {
                let output = TorrentInfoOutput::from(&torrent_info);
                println!("{}", serde_json::to_string_pretty(&output)?);
            } else {
                print_torrent_info(&torrent_info);
            }
        }

        Commands::Clients { json } => {
            load_client_definitions();

            let clients = ClientsOutput::new();

            if json {
                println!("{}", serde_json::to_string_pretty(&clients)?);
            } else {
                println!("Supported BitTorrent Clients:");
                println!();
                for client in &clients.clients {
                    println!(
                        "  {:14} {} (default: {})",
                        client.id, client.name, client.default_version
                    );
                }
                println!();
                println!("Use --client <id> to select a client.");
            }
        }

        Commands::Config { init, path, show, json: json_output } => {
            let config_path = rustatio_core::AppConfig::default_path();

            if path {
                if json_output {
                    println!(
                        "{}",
                        serde_json::json!({ "path": config_path.display().to_string() })
                    );
                } else {
                    println!("{}", config_path.display());
                }
            } else if init {
                if config_path.exists() {
                    if json_output {
                        json::OutputEvent::error("Config file already exists").emit();
                    } else {
                        eprintln!("Config file already exists at: {}", config_path.display());
                        eprintln!("Use --show to view current config.");
                    }
                    std::process::exit(1);
                }

                // Create parent directory
                if let Some(parent) = config_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }

                // Write default config
                let config = rustatio_core::AppConfig::default();
                config.save(&config_path)?;

                if json_output {
                    println!(
                        "{}",
                        serde_json::json!({
                            "created": true,
                            "path": config_path.display().to_string()
                        })
                    );
                } else {
                    println!("Created default config at: {}", config_path.display());
                }
            } else if show {
                if !config_path.exists() {
                    if json_output {
                        json::OutputEvent::error("No config file found").emit();
                    } else {
                        eprintln!("No config file found at: {}", config_path.display());
                        eprintln!("Use --init to create one.");
                    }
                    std::process::exit(1);
                }

                let content = std::fs::read_to_string(&config_path)?;

                if json_output {
                    let config = rustatio_core::AppConfig::load(&config_path)?;
                    println!("{}", serde_json::to_string_pretty(&config)?);
                } else {
                    println!("# Config file: {}", config_path.display());
                    println!();
                    println!("{content}");
                }
            } else {
                // Show help if no subcommand
                println!("Config management commands:");
                println!();
                println!("  rustatio config --path   Show config file path");
                println!("  rustatio config --init   Create default config file");
                println!("  rustatio config --show   Show current configuration");
            }
        }

        Commands::Sessions { delete, clear, path, json: json_output } => {
            if path {
                let sessions_dir = Session::sessions_dir();
                if json_output {
                    println!(
                        "{}",
                        serde_json::json!({ "path": sessions_dir.display().to_string() })
                    );
                } else {
                    println!("{}", sessions_dir.display());
                }
            } else if clear {
                let sessions = Session::list_all()?;
                let count = sessions.len();

                for summary in sessions {
                    if let Some(session) = Session::load_for_hash(&summary.info_hash) {
                        let _ = session.delete();
                    }
                }

                if json_output {
                    println!("{}", serde_json::json!({ "deleted": count }));
                } else {
                    println!("Deleted {count} session(s)");
                }
            } else if let Some(hash) = delete {
                if let Some(session) = Session::load_for_hash(&hash) {
                    session.delete()?;
                    if json_output {
                        println!("{}", serde_json::json!({ "deleted": true, "info_hash": hash }));
                    } else {
                        println!("Deleted session for {hash}");
                    }
                } else {
                    if json_output {
                        json::OutputEvent::error(format!("Session not found: {hash}")).emit();
                    } else {
                        eprintln!("Session not found: {hash}");
                    }
                    std::process::exit(1);
                }
            } else {
                // List all sessions
                let sessions = Session::list_all()?;

                if json_output {
                    println!("{}", serde_json::to_string_pretty(&sessions)?);
                } else if sessions.is_empty() {
                    println!("No saved sessions found.");
                    println!();
                    println!(
                        "Sessions are created when you run `rustatio start` (saved by default)."
                    );
                    println!("Starting the same torrent again continues its session.");
                } else {
                    use comfy_table::{
                        presets::UTF8_FULL_CONDENSED, Cell, Color, ContentArrangement, Table,
                    };

                    let mut table = Table::new();
                    table
                        .load_style(UTF8_FULL_CONDENSED)
                        .set_content_arrangement(ContentArrangement::Dynamic)
                        .set_header(vec![
                            Cell::new("#").fg(Color::DarkGrey),
                            Cell::new("Torrent").fg(Color::Cyan),
                            Cell::new("Uploaded").fg(Color::Green),
                            Cell::new("Ratio").fg(Color::Yellow),
                            Cell::new("Time").fg(Color::Blue),
                            Cell::new("Last Active").fg(Color::Magenta),
                        ]);

                    for (i, session) in sessions.iter().enumerate() {
                        // Truncate name if too long
                        let name = shorten(&session.torrent_name, 45);

                        // Format seed time
                        let seed_time = json::format_duration(session.total_seed_time_secs);

                        // Format last active (relative time)
                        let last_active = format_relative_time(session.updated_at);

                        table.add_row(vec![
                            Cell::new(i + 1).fg(Color::DarkGrey),
                            Cell::new(name),
                            Cell::new(format_bytes(session.uploaded)).fg(Color::Green),
                            Cell::new(&session.ratio_display).fg(Color::Yellow),
                            Cell::new(seed_time).fg(Color::Blue),
                            Cell::new(last_active).fg(Color::Magenta),
                        ]);
                    }

                    println!("{table}");
                    println!();

                    // Show info hashes in a separate section for easy copying
                    println!("Session Hashes (for resume/delete):");
                    for (i, session) in sessions.iter().enumerate() {
                        println!("  {} → {}", i + 1, session.info_hash);
                    }
                    println!();
                    println!("Commands:");
                    println!("  rustatio resume <hash>            Resume a session by hash");
                    println!("  rustatio start <file>             Continue by torrent file");
                    println!("  rustatio sessions --delete <hash> Delete a session");
                }
            }
        }

        Commands::Completions { shell } => {
            Cli::generate_completions(shell.into());
        }
    }

    Ok(())
}

/// Pick up the clients defined in the default config file (`[[clients]]`), if it exists.
/// Loading the config registers them; nothing is created or written.
/// Totals and times a `start` begins with.
#[derive(Debug, Default, PartialEq, Eq)]
struct StartTotals {
    uploaded: u64,
    downloaded: u64,
    elapsed_secs: u64,
    seeding_secs: u64,
}

/// The totals of the saved session of the torrent, with the ones given on the command line
/// first.
fn start_totals(
    uploaded: Option<u64>,
    downloaded: Option<u64>,
    session: Option<&Session>,
) -> StartTotals {
    StartTotals {
        uploaded: uploaded.or_else(|| session.map(|s| s.uploaded)).unwrap_or(0),
        downloaded: downloaded.or_else(|| session.map(|s| s.downloaded)).unwrap_or(0),
        elapsed_secs: session.map_or(0, |s| s.total_seed_time_secs),
        seeding_secs: session.map_or(0, Session::seeding_secs),
    }
}

/// The proxy of the run. Ends the program when the saved session ran through one and none is given.
fn proxy_or_exit(
    option: Option<String>,
    no_proxy: bool,
    session: Option<&Session>,
    json: bool,
) -> Option<rustatio_core::ProxySettings> {
    if no_proxy {
        return None;
    }
    let proxied = session.is_some_and(|session| session.options.proxied);
    let proxy = network::wanted(option, std::env::var(network::PROXY_VARIABLE).ok());
    if let Err(message) = network::check_session(proxied, proxy.as_ref()) {
        if json {
            json::OutputEvent::error(message).emit();
        } else {
            eprintln!("Error: {message}");
        }
        std::process::exit(1);
    }
    proxy
}

/// The completion a `start` begins with: the one given, the one of the saved session, or 0.
fn start_completion(given: Option<f64>, session: Option<&Session>) -> f64 {
    given.or_else(|| session.map(|session| session.completion_percent)).unwrap_or(0.0)
}

fn load_client_definitions() {
    let config_path = rustatio_core::AppConfig::default_path();
    if config_path.exists() {
        let _ = rustatio_core::AppConfig::load(&config_path);
    }
}

/// Load configuration from file or use defaults
fn load_config(
    config_path: Option<&std::path::PathBuf>,
    json_mode: bool,
) -> rustatio_core::AppConfig {
    config_path.map_or_else(rustatio_core::AppConfig::load_or_default, |path| {
        match rustatio_core::AppConfig::load(path) {
            Ok(config) => config,
            Err(e) => {
                if json_mode {
                    json::OutputEvent::error(format!("Failed to load config: {e}")).emit();
                } else {
                    eprintln!("Warning: Failed to load config from {}: {e}", path.display());
                    eprintln!("Using default configuration.");
                }
                rustatio_core::AppConfig::default()
            }
        }
    })
}

fn print_torrent_info(torrent: &rustatio_core::TorrentInfo) {
    println!("Torrent Information");
    println!("===================");
    println!();
    println!("Name:        {}", torrent.name);
    println!("Size:        {}", format_bytes(torrent.total_size));
    println!("Info Hash:   {}", torrent.info_hash_hex());
    println!();
    println!("Tracker:     {}", torrent.announce);

    if let Some(ref list) = torrent.announce_list {
        if !list.is_empty() {
            println!("Announce List:");
            for (i, tier) in list.iter().enumerate() {
                for url in tier {
                    println!("  Tier {}: {}", i + 1, url);
                }
            }
        }
    }

    println!();
    println!("Pieces:      {} x {}", torrent.num_pieces, format_bytes(torrent.piece_length));

    if let Some(date) = torrent.creation_date {
        if let Some(dt) = chrono::DateTime::from_timestamp(date, 0) {
            println!("Created:     {}", dt.format("%Y-%m-%d %H:%M:%S UTC"));
        }
    }

    if let Some(ref by) = torrent.created_by {
        println!("Created By:  {by}");
    }

    if let Some(ref comment) = torrent.comment {
        println!("Comment:     {comment}");
    }

    println!();

    if torrent.is_single_file {
        println!("Type:        Single file");
    } else {
        let file_count =
            if torrent.file_count > 0 { torrent.file_count } else { torrent.files.len() };
        println!("Type:        Multi-file ({file_count} files)");
        println!();
        println!("Files:");
        for file in &torrent.files {
            let path = file.path.join("/");
            println!("  {:>12}  {}", format_bytes(file.length), path);
        }
    }
}

/// Format a datetime as relative time (e.g., "2h ago", "3d ago")
fn format_relative_time(dt: chrono::DateTime<chrono::Utc>) -> String {
    let now = chrono::Utc::now();
    let duration = now.signed_duration_since(dt);

    if duration.num_seconds() < 60 {
        "just now".to_string()
    } else if duration.num_minutes() < 60 {
        format!("{}m ago", duration.num_minutes())
    } else if duration.num_hours() < 24 {
        format!("{}h ago", duration.num_hours())
    } else if duration.num_days() < 30 {
        format!("{}d ago", duration.num_days())
    } else if duration.num_days() < 365 {
        format!("{}mo ago", duration.num_days() / 30)
    } else {
        format!("{}y ago", duration.num_days() / 365)
    }
}

/// `text` in at most `max` characters, cut with an ellipsis.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max - 1).collect();
    format!("{kept}…")
}

#[cfg(test)]
mod tests {
    use super::{shorten, start_completion, start_totals, StartTotals};
    use crate::session::{Session, SessionInit};

    fn saved_session() -> Session {
        let mut session = Session::new(SessionInit {
            info_hash: "ab".into(),
            torrent_name: "t".into(),
            torrent_path: "/t.torrent".into(),
            torrent_size: 1024,
            client: "qbittorrent".into(),
            client_version: None,
        });
        session.uploaded = 9_000;
        session.downloaded = 1_024;
        session.total_seed_time_secs = 7_200;
        session.total_seeding_secs = Some(3_600);
        session
    }

    #[test]
    fn a_start_goes_on_from_the_totals_of_the_saved_session() {
        let session = saved_session();
        // Before the fix, a start began again from 0 and overwrote them
        let totals = start_totals(None, None, Some(&session));
        let expected = StartTotals {
            uploaded: 9_000,
            downloaded: 1_024,
            elapsed_secs: 7_200,
            seeding_secs: 3_600,
        };
        assert_eq!(totals, expected);
        // A value given on the command line wins
        let totals = start_totals(Some(5), None, Some(&session));
        assert_eq!((totals.uploaded, totals.downloaded), (5, 1_024));
        assert_eq!(start_totals(None, None, None), StartTotals::default());
    }

    #[test]
    fn a_session_of_an_older_version_seeded_all_its_time_when_complete() {
        let mut session = saved_session();
        session.version = 1;
        session.total_seeding_secs = None;
        session.completion_percent = 100.0;
        assert_eq!(session.seeding_secs(), 7_200);
        session.completion_percent = 30.0;
        assert_eq!(session.seeding_secs(), 0);
        session.total_seeding_secs = Some(0);
        session.completion_percent = 100.0;
        assert_eq!(session.seeding_secs(), 7_200, "counted from 0: repaired");
        session.version = Session::VERSION;
        assert_eq!(session.seeding_secs(), 0, "a current session is kept");
    }

    #[test]
    fn a_resumed_start_goes_on_from_the_completion_of_its_session() {
        let mut session = Session::new(SessionInit {
            info_hash: "ab".into(),
            torrent_name: "t".into(),
            torrent_path: "/t.torrent".into(),
            torrent_size: 1024,
            client: "qbittorrent".into(),
            client_version: None,
        });
        session.completion_percent = 100.0;
        // Before the fix, a seeded torrent started again from 0 %
        assert!((start_completion(None, Some(&session)) - 100.0).abs() < f64::EPSILON);
        assert!((start_completion(Some(40.0), Some(&session)) - 40.0).abs() < f64::EPSILON);
        assert!(start_completion(None, None).abs() < f64::EPSILON);
    }

    #[test]
    fn a_long_name_is_cut_between_two_characters() {
        assert_eq!(shorten("short", 45), "short");
        let name = "é".repeat(60);
        assert_eq!(shorten(&name, 45), format!("{}…", "é".repeat(44)));
    }
}
