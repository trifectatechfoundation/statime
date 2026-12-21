use std::{path::Path, process::ExitCode};

use clap::{Args, Subcommand};

use crate::cli::util::observe;

#[derive(Debug, Args)]
pub struct MetricsArgs {
    #[command(subcommand)]
    command: Option<MetricsCommand>,
}

#[derive(Debug, Args)]
pub struct ShowArgs {}

#[derive(Debug, Subcommand)]
enum MetricsCommand {
    /// List the servers
    Show(ShowArgs),
}

pub async fn run(config: Option<&Path>, args: MetricsArgs) -> Result<(), ExitCode> {
    match args.command {
        Some(MetricsCommand::Show(args)) => run_show(config, args).await,
        None => Ok(()),
    }
}

pub async fn run_show(config: Option<&Path>, _args: ShowArgs) -> Result<(), ExitCode> {
    let output = observe(config).await?;

    let mut buf = String::new();
    if let Err(e) = crate::metrics::format_state(&mut buf, &output) {
        eprintln!("Failed to encode prometheus data: {e}");

        return Err(ExitCode::FAILURE);
    }

    println!("{buf}");

    Ok(())
}
