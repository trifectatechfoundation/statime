use std::{path::Path, process::ExitCode};

use clap::{Args, Subcommand};

use crate::{
    cli::util::{control, load_config_with_fallback},
    daemon::{config::NetworkAddress, observer::ControlRequest},
};

#[derive(Debug, Args)]
pub struct SourceArgs {
    #[command(subcommand)]
    command: Option<SourceCommand>,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// Whether to use NTS for the new source
    #[command(flatten)]
    nts: NtsFlag,

    /// Address of the new source
    address: NetworkAddress,
}

/// Whether to use NTS for a source
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct NtsFlag {
    /// Use NTS for this source
    #[arg(long)]
    nts: bool,

    /// Do not use NTS for this source
    #[arg(long)]
    no_nts: bool,
}

impl NtsFlag {
    /// Return whether NTS should be enabled or not
    fn get(&self) -> bool {
        self.nts
    }
}

#[derive(Debug, Args)]
pub struct RemoveArgs {}

#[derive(Debug, Subcommand)]
enum SourceCommand {
    /// Add a new source to the running daemon
    Add(AddArgs),
    /// Remove an existing source from the running daemon
    Remove(RemoveArgs),
}

pub async fn run(config: Option<&Path>, args: SourceArgs) -> Result<(), ExitCode> {
    match args.command {
        Some(SourceCommand::Add(add_args)) => run_add(config, add_args).await,
        Some(SourceCommand::Remove(rm_args)) => run_remove(config, rm_args),
        None => Ok(()),
    }
}

async fn run_add(config: Option<&Path>, args: AddArgs) -> Result<(), ExitCode> {
    let config = load_config_with_fallback(config);
    let request = if args.nts.get() {
        ControlRequest::CreateNtpNtsSpawner {
            address: args.address,
        }
    } else {
        ControlRequest::CreateNtpSpawner {
            address: args.address,
        }
    };

    let _response = control(config, &request).await?;

    Ok(())
}

fn run_remove(_config: Option<&Path>, _args: RemoveArgs) -> Result<(), ExitCode> {
    todo!()
}
