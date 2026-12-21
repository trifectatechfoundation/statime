use std::{path::Path, process::ExitCode};

use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct LinkArgs {
    #[command(subcommand)]
    command: Option<LinkCommand>,
}

#[derive(Debug, Args)]
pub struct RemoveArgs {}

#[derive(Debug, Subcommand)]
enum LinkCommand {
    /// Remove an existing link from the running daemon
    Remove(RemoveArgs),
}

pub fn run(config: Option<&Path>, args: LinkArgs) -> Result<(), ExitCode> {
    match args.command {
        Some(LinkCommand::Remove(rm_args)) => run_remove(config, rm_args),
        None => Ok(()),
    }
}

fn run_remove(_config: Option<&Path>, _args: RemoveArgs) -> Result<(), ExitCode> {
    todo!()
}
