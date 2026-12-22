use std::{path::Path, process::ExitCode};

use clap::{Args, Subcommand};
use serde::Serialize;
use statime_base::Duration;

use crate::cli::util::{Optional, observe, observe_from_control};

use crate::daemon::ObservableState;
use crate::daemon::observer::ObservableSpawnerState;
use crate::daemon::spawn::SpawnerId;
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
pub struct ListArgs {
    /// Output as json
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// Whether to use NTS for the new source
    #[command(flatten)]
    nts: NtsFlag,

    /// Whether to use bursting for the new source
    #[arg(long)]
    iburst: bool,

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
pub struct RemoveArgs {
    #[command(flatten)]
    target: TargetFlag,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct TargetFlag {
    /// Remove the source with the given identifier
    #[arg(short = 'i', long)]
    id: Option<SpawnerId>,

    /// Remove the source with the given name
    #[arg(short = 'n', long)]
    name: Option<String>,
}

impl TargetFlag {
    fn matches_spawner(&self, spawner: &ObservableSpawnerState) -> bool {
        if let Some(sid) = self.id {
            spawner.id == sid
        } else if let Some(name) = &self.name {
            spawner.name.as_ref() == name
        } else {
            false
        }
    }
}

#[derive(Debug, Subcommand)]
enum SourceCommand {
    /// List sources of the daemon
    List(ListArgs),
    /// Add a new source to the running daemon
    Add(AddArgs),
    /// Remove an existing source from the running daemon
    #[command(aliases = ["rm"])]
    Remove(RemoveArgs),
}

pub async fn run(config: Option<&Path>, args: SourceArgs) -> Result<(), ExitCode> {
    match args.command {
        Some(SourceCommand::List(list_args)) => run_list(config, list_args).await,
        Some(SourceCommand::Add(add_args)) => run_add(config, add_args).await,
        Some(SourceCommand::Remove(rm_args)) => run_remove(config, rm_args).await,
        None => Ok(()),
    }
}

async fn run_add(config: Option<&Path>, args: AddArgs) -> Result<(), ExitCode> {
    let config = load_config_with_fallback(config);
    let request = if args.nts.get() {
        ControlRequest::CreateNtpNtsSpawner {
            address: args.address,
            iburst: args.iburst,
        }
    } else {
        ControlRequest::CreateNtpSpawner {
            address: args.address,
            iburst: args.iburst,
        }
    };

    let _response = control(&config, &request).await?;

    Ok(())
}

async fn run_remove(config: Option<&Path>, args: RemoveArgs) -> Result<(), ExitCode> {
    let config = load_config_with_fallback(config);

    let observable_state = observe_from_control(&config).await?;
    let res = observable_state
        .spawners
        .into_iter()
        .filter(|s| args.target.matches_spawner(s))
        .collect::<Vec<_>>();

    if let Some(spawner) = res.first()
        && res.len() == 1
    {
        control(&config, &ControlRequest::DeleteSpawner(spawner.id)).await?;
    } else if res.len() > 1 {
        eprintln!(
            "Warning: found multiple sources that matched, have you tried using the source id to remove the source?"
        );
    } else if res.is_empty() {
        eprintln!("Warning: no source matched");
    }

    Ok(())
}

async fn run_list(config: Option<&Path>, args: ListArgs) -> Result<(), ExitCode> {
    let output = observe(config).await?;

    if args.json {
        print_list_json(&output)
    } else {
        print_list_plain(output);
        Ok(())
    }
}

fn print_list_json(output: &ObservableState) -> Result<(), ExitCode> {
    #[derive(Serialize)]
    struct LinkJson {
        id: String,
        name: String,
        active: bool,
        offset_s: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        delay_s: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        age_last_measurement_s: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        request_interval_s: Option<f64>,
    }

    #[derive(Serialize)]
    struct SpawnerJson {
        id: String,
        name: String,
        kind: String,
        desired_count: usize,
        links: Vec<LinkJson>,
    }

    let spawners: Vec<_> = output
        .spawners
        .iter()
        .map(|spawner| SpawnerJson {
            id: spawner.id.to_string(),
            name: spawner.name.clone().into_owned(),
            kind: spawner.kind.clone().into_owned(),
            desired_count: spawner.desired_links,
            links: spawner
                .driven_links
                .iter()
                .map(|link| LinkJson {
                    id: format!("{}/{}", spawner.id, link.link_id),
                    active: link.active,
                    name: link
                        .network_address
                        .clone()
                        .unwrap_or_else(|| link.name.clone())
                        .into_owned(),
                    offset_s: link.offset.as_seconds(),
                    delay_s: link.delay.map(Duration::as_seconds),
                    age_last_measurement_s: link
                        .last_measurement
                        .map(|m| (output.program.now - m).as_seconds()),
                    request_interval_s: link
                        .request_interval
                        .as_ref()
                        .map(core::time::Duration::as_secs_f64),
                })
                .collect(),
        })
        .collect();

    if let Err(e) = serde_json::to_writer_pretty(std::io::stdout(), &spawners) {
        eprintln!("Internal error: Could not serialize spawner list to json: {e}");
        return Err(ExitCode::FAILURE);
    }
    println!();

    Ok(())
}

fn print_list_plain(mut output: ObservableState) {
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
                Optional(link.delay),
                Optional(
                    link.last_measurement
                        .map(|last_measurement| output.program.now - last_measurement)
                ),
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
}
