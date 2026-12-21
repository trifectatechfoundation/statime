use std::{path::Path, process::ExitCode};

use clap::Args;

use crate::daemon::tracing::LogLevel;

#[derive(Debug, Args)]
pub struct RunArgs {
    /// Change the log level compared to the configuration
    #[arg(short, long)]
    pub log_level: Option<LogLevel>,

    #[command(flatten)]
    pub clock_steering: ClockSteeringFlag,
}

#[derive(Debug, Args)]
#[group(multiple = false)]
pub struct ClockSteeringFlag {
    /// Enable system clock steering (overrides configuration)
    #[arg(short = 's', long)]
    pub clock_steering: bool,

    /// Disable system clock steering (overrides configuration)
    #[arg(short = 'x', long)]
    pub no_clock_steering: bool,
}

impl ClockSteeringFlag {
    pub fn get(&self) -> Option<bool> {
        match (self.clock_steering, self.no_clock_steering) {
            (true, _) => Some(true),
            (_, true) => Some(false),
            _ => None,
        }
    }
}

pub fn run(config: Option<&Path>, args: &RunArgs) -> ExitCode {
    if let Err(err) = crate::daemon::run(config, args) {
        eprintln!("{err}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
