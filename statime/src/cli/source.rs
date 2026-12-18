use std::{path::Path, process::ExitCode};

use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct SourceArgs {
    #[command(subcommand)]
    command: Option<SourceCommand>,
}

#[derive(Debug, Args)]
pub struct AddArgs {}

#[derive(Debug, Args)]
pub struct RemoveArgs {}

#[derive(Debug, Subcommand)]
enum SourceCommand {
    /// Add a new source to the running daemon
    Add(AddArgs),
    /// Remove an existing source from the running daemon
    Remove(RemoveArgs),
}

pub fn run(config: Option<&Path>, args: SourceArgs) -> std::io::Result<ExitCode> {
    match args.command {
        Some(SourceCommand::Add(add_args)) => run_add(config, add_args),
        Some(SourceCommand::Remove(rm_args)) => run_remove(config, rm_args),
        None => Ok(ExitCode::SUCCESS),
    }
}

fn run_add(_config: Option<&Path>, _args: AddArgs) -> std::io::Result<ExitCode> {
    todo!()
}

fn run_remove(_config: Option<&Path>, _args: RemoveArgs) -> std::io::Result<ExitCode> {
    todo!()
}
