use clap::{ArgAction, Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};
use tokio::runtime::Builder;

use crate::{
    cli::{
        link::LinkArgs, metrics::MetricsArgs, run::RunArgs, server::ServerArgs, source::SourceArgs,
        status::StatusArgs,
    },
    force_sync::force_sync,
};

mod link;
mod metrics;
pub(crate) mod run;
mod server;
mod source;
mod status;
mod util;
mod validate;

pub fn run_on_current_thread(
    fut: impl Future<Output = Result<(), ExitCode>>,
) -> Result<(), ExitCode> {
    match Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt.block_on(fut),
        Err(e) => {
            eprintln!("Internal error: could not start runtime: {e}");
            Err(ExitCode::FAILURE)
        }
    }
}

pub fn main() -> ExitCode {
    let args = StatimeCli::parse();

    match args.command {
        Some(StatimeCliCommand::Run(run_args)) => run::run(args.config.as_deref(), &run_args),
        Some(StatimeCliCommand::Validate) => validate::run(args.config.as_deref()),
        Some(StatimeCliCommand::ForceSync) => {
            run_on_current_thread(force_sync(args.config.as_deref()))
                .err()
                .unwrap_or(ExitCode::SUCCESS)
        }
        Some(StatimeCliCommand::Status(status_args)) => {
            run_on_current_thread(status::run(args.config.as_deref(), status_args))
                .err()
                .unwrap_or(ExitCode::SUCCESS)
        }
        Some(StatimeCliCommand::Metrics(metrics_args)) => {
            run_on_current_thread(metrics::run(args.config.as_deref(), metrics_args))
                .err()
                .unwrap_or(ExitCode::SUCCESS)
        }
        Some(StatimeCliCommand::Source(source_args)) => {
            run_on_current_thread(source::run(args.config.as_deref(), source_args))
                .err()
                .unwrap_or(ExitCode::SUCCESS)
        }
        Some(StatimeCliCommand::Server(server_args)) => {
            run_on_current_thread(server::run(args.config.as_deref(), server_args))
                .err()
                .unwrap_or(ExitCode::SUCCESS)
        }
        Some(StatimeCliCommand::Link(link_args)) => {
            run_on_current_thread(link::run(args.config.as_deref(), link_args))
                .err()
                .unwrap_or(ExitCode::SUCCESS)
        }
        None => ExitCode::SUCCESS,
    }
}

/// Management CLI for the statime time synchronization daemon.
///
/// Many of the commands require access to the control and/or observation
/// socket. The paths for these will be read from the configuration file
/// passed (or the default file if not given).
#[derive(Debug, Parser)]
#[command(version, disable_version_flag = true, disable_help_flag = true)]
struct StatimeCli {
    /// Which configuration file to use
    #[arg(short, long, global = true)]
    config: Option<PathBuf>,

    /// Print version
    #[arg(short = 'v', long, action = ArgAction::Version)]
    version: Option<bool>,

    /// Print help about the current command
    #[arg(short, long, global = true, action = ArgAction::Help)]
    help: Option<bool>,

    #[command(subcommand)]
    command: Option<StatimeCliCommand>,
}

#[derive(Debug, Subcommand)]
enum StatimeCliCommand {
    /// Run the statime daemon
    Run(RunArgs),

    /// Validate the given configuration file
    Validate,
    /// Display current status of the statime daemon.
    ///
    /// This can display the current status of the daemon either in plain human
    /// readable text or by outputting the current status of all metrics known
    /// to the daemon. See the --format option to control this.
    Status(StatusArgs),
    /// Commands for working with the metrics of the statime daemon.
    Metrics(MetricsArgs),
    /// Force a manual synchronization of the clock
    ForceSync,
    /// Commands to manipulate sources
    #[command(aliases = ["sources"])]
    Source(SourceArgs),
    /// Commands for listing servers
    #[command(aliases = ["servers"])]
    Server(ServerArgs),
    /// Commands to manipulate links
    #[command(aliases = ["links"])]
    Link(LinkArgs),
}
