use std::{path::Path, process::ExitCode};

use clap::{Args, Subcommand};
use statime_base::Duration;

use crate::cli::util::{Optional, observe};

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
pub struct ListArgs {}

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
    /// List sources of the daemon
    List(ListArgs),
    /// Add a new source to the running daemon
    Add(AddArgs),
    /// Remove an existing source from the running daemon
    Remove(RemoveArgs),
}

pub async fn run(config: Option<&Path>, args: SourceArgs) -> Result<(), ExitCode> {
    match args.command {
        Some(SourceCommand::List(list_args)) => run_list(config, list_args).await,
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

async fn run_list(config: Option<&Path>, _args: ListArgs) -> Result<(), ExitCode> {
    let mut output = observe(config).await?;

    println!("{:<60} {:>9}", "Sources:", "age of");
    println!(
        "{:<4} {:<5} {:<27} {:>10} {:>10} {:>9} {:>8}",
        "", "", "", "", "", "last mea-", "poll"
    );
    println!(
        "{:<4} {:<5} {:<27} {:>10} {:>10} {:>9} {:>8}",
        "used", "id", "name", "offset", "delay", "surement", "interval"
    );
    println!(
        "{:=^4}={:=^5}={:=^27}={:=^10}={:=^10}={:=^9}={:=^8}",
        "", "", "", "", "", "", ""
    );

    output.spawners.sort_by_key(|spawner| spawner.id);

    for mut spawner in output.spawners {
        let link_info = if spawner.desired_links > 1 {
            &format!(" {}/{}", spawner.driven_links.len(), spawner.desired_links)
        } else {
            ""
        };
        println!(
            "{:^4} {:<5} {} ({}{})",
            "", spawner.id, spawner.name, spawner.kind, link_info
        );
        spawner.driven_links.sort_by_key(|link| link.link_id);
        for link in spawner.driven_links {
            let id = format!("{}/{}", spawner.id, link.link_id);
            println!(
                "{:^4} {:<5} {:<27} {:>+10.3} {:>10.3} {:>9.1} {:>8.1}",
                if link.active { "X" } else { "" },
                id,
                link.network_address.unwrap_or(link.name),
                link.offset,
                link.delay.unwrap_or(Duration::ZERO),
                link.last_measurement
                    .map_or(Duration::ZERO, |last_measurement| output.program.now
                        - last_measurement),
                Optional(
                    link.request_interval
                        .map(|v| Duration::from_f64_seconds(v.as_secs_f64()))
                ),
            );
        }
        println!(
            "{:-^4}-{:-^5}-{:-^27}-{:-^10}-{:-^10}-{:-^9}-{:-^8}",
            "", "", "", "", "", "", ""
        );
    }
    Ok(())
}
