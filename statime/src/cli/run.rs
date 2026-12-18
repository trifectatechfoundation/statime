use std::{path::Path, process::ExitCode};

use clap::{ArgAction, Args};

use crate::daemon::tracing::LogLevel;

#[derive(Debug, Args)]
pub struct RunArgs {
    /// Change the log level compared to the configuration
    #[arg(short, long)]
    pub log_level: Option<LogLevel>,

    /// Disable system clock steering
    #[arg(short = 'x', long = "no-clock-steering", action = ArgAction::SetFalse)]
    pub clock_steering: bool,
}

pub fn run(config: Option<&Path>, args: &RunArgs) -> ExitCode {
    if let Err(err) = crate::daemon::run(config, args) {
        eprintln!("{err}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
