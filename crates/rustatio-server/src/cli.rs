//! Command-line flags of the standalone server. Everything else is configured through
//! environment variables.

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Run,
    Version,
    Help,
}

pub fn action<I>(args: I) -> Action
where
    I: IntoIterator<Item = String>,
{
    for arg in args {
        match arg.as_str() {
            "-V" | "--version" => return Action::Version,
            "-h" | "--help" => return Action::Help,
            _ => {}
        }
    }

    Action::Run
}

pub fn version() -> String {
    format!("rustatio-server {}", env!("CARGO_PKG_VERSION"))
}

pub fn help() -> String {
    format!(
        "{}\n\n\
         Usage: rustatio-server [--version] [--help]\n\n\
         Configuration is read from environment variables, among them:\n  \
         PORT          port of the web UI and API (default 8080)\n  \
         DATA_DIR      writable data directory (default /data)\n  \
         WATCH_DIR     folder of .torrent files to load automatically (default /torrents, used if it exists)\n  \
         AUTH_TOKEN    secret token protecting the web UI and API\n  \
         RUST_LOG      log level (error, warn, info, debug, trace)\n\n\
         See the README for the full list.",
        version()
    )
}

#[cfg(test)]
mod tests {
    use super::{action, Action};

    #[test]
    fn detects_version_flags() {
        for flag in ["-V", "--version"] {
            assert_eq!(action([flag.to_string()]), Action::Version);
        }
    }

    #[test]
    fn detects_help_flags() {
        for flag in ["-h", "--help"] {
            assert_eq!(action([flag.to_string()]), Action::Help);
        }
    }

    #[test]
    fn defaults_to_run() {
        assert_eq!(action(std::iter::empty()), Action::Run);
        assert_eq!(action(["--unknown".to_string()]), Action::Run);
    }
}
