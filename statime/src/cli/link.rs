use std::{fmt, num::ParseIntError, path::Path, process::ExitCode};

use clap::{Args, Subcommand};

use crate::{
    cli::util::{control, load_config_with_fallback, observe_from_control},
    daemon::{
        observer::{ControlRequest, ObservableDrivenLink},
        spawn::SpawnerId,
    },
};

#[derive(Debug, Args)]
pub struct LinkArgs {
    #[command(subcommand)]
    command: Option<LinkCommand>,
}

#[derive(Debug, Args)]
struct RemoveArgs {
    #[command(flatten)]
    target: TargetFlag,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
struct TargetFlag {
    /// Remove the link with the given identifier
    #[arg(short = 'i', long)]
    id: Option<String>,

    /// Remove the link with the given address
    #[arg(short = 'a', long)]
    address: Option<String>,
}

#[derive(Debug)]
enum InvalidLinkId {
    MissingSlash,
    InvalidSpawnerId(ParseIntError),
    InvalidLinkNum(ParseIntError),
}

impl fmt::Display for InvalidLinkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InvalidLinkId::MissingSlash => write!(f, "Missing slash in link id"),
            InvalidLinkId::InvalidSpawnerId(e) => {
                write!(f, "Could not parse source number: {e}")
            }
            InvalidLinkId::InvalidLinkNum(e) => {
                write!(f, "Could not parse link number: {e}")
            }
        }
    }
}

impl std::error::Error for InvalidLinkId {}

impl TargetFlag {
    fn create_filter(&self) -> Result<TargetFilter, InvalidLinkId> {
        if let Some(link_id) = &self.id {
            // Find the spawner and link id numbers (separated by slash)
            let Some((spawner_id, link_num)) = link_id.split_once('/') else {
                return Err(InvalidLinkId::MissingSlash);
            };

            let spawner_id = spawner_id
                .parse()
                .map_err(InvalidLinkId::InvalidSpawnerId)?;
            let link_num = link_num.parse().map_err(InvalidLinkId::InvalidLinkNum)?;

            Ok(TargetFilter {
                id: Some((spawner_id, link_num)),
                address: None,
            })
        } else {
            Ok(TargetFilter {
                id: None,
                address: self.address.clone(),
            })
        }
    }
}

struct TargetFilter {
    id: Option<(SpawnerId, usize)>,
    address: Option<String>,
}

impl TargetFilter {
    fn matches_link(&self, spawner: SpawnerId, link: &ObservableDrivenLink) -> bool {
        if let Some((spawner_id, link_num)) = self.id {
            spawner == spawner_id && link.link_id.inner_unique_identifier() == link_num
        } else if let (Some(addr), Some(link_addr)) = (&self.address, &link.network_address) {
            addr == link_addr.as_ref()
        } else {
            false
        }
    }
}

#[derive(Debug, Subcommand)]
enum LinkCommand {
    /// Remove an existing link from the running daemon
    #[command(aliases = ["rm"])]
    Remove(RemoveArgs),
}

pub async fn run(config: Option<&Path>, args: LinkArgs) -> Result<(), ExitCode> {
    match args.command {
        Some(LinkCommand::Remove(rm_args)) => run_remove(config, rm_args).await,
        None => Ok(()),
    }
}

async fn run_remove(config: Option<&Path>, args: RemoveArgs) -> Result<(), ExitCode> {
    let config = load_config_with_fallback(config);

    let observable_state = observe_from_control(&config).await?;

    let link_filter = match args.target.create_filter() {
        Ok(filter) => filter,
        Err(e) => {
            eprintln!("You provided an invalid id: {e}");
            return Err(ExitCode::FAILURE);
        }
    };

    // create a reference to allow moving into multiple closures below
    let link_filter = &link_filter;

    let res = observable_state
        .spawners
        .into_iter()
        .flat_map(|s| {
            let sid = s.id;
            s.driven_links
                .into_iter()
                .filter(move |l| link_filter.matches_link(sid, l))
        })
        .collect::<Vec<_>>();
    if let Some(link) = res.first()
        && res.len() == 1
    {
        control(&config, &ControlRequest::DeleteLink(link.link_id)).await?;
    } else if res.len() > 1 {
        eprintln!(
            "Warning: found multiple links that matched, have you tried using the link id to remove the link?"
        );
    } else if res.is_empty() {
        eprintln!("Warning: no link matched, maybe the link was already removed?");
    }

    Ok(())
}
