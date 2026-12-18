use std::{path::Path, process::ExitCode};

use tracing_subscriber::util::SubscriberInitExt;

use crate::daemon::{Config, tracing::LogLevel};

pub fn run(config: Option<&Path>) -> ExitCode {
    // Late completion not needed, so ignore result.
    crate::daemon::tracing::tracing_init(LogLevel::Info, None, true)
        .0
        .init();
    match Config::from_args(config.as_ref(), false, vec![], vec![]) {
        Ok(config) => {
            if config.check() {
                eprintln!("Config looks good");
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("Error: Could not load configuration: {e}");
            ExitCode::FAILURE
        }
    }
}
