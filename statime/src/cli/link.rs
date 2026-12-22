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
    id: Option<UserLinkId>,

    /// Remove the link with the given name
    #[arg(short = 'n', long)]
    name: Option<String>,
}

impl TargetFlag {
    fn matches_link(&self, spawner: SpawnerId, link: &ObservableDrivenLink) -> bool {
        if let Some(uid) = self.id {
            spawner == uid.spawner_id && link.link_id.inner_unique_identifier() == uid.link_num
        } else if let Some(name) = &self.name {
            link.network_address
                .as_ref()
                .is_some_and(|addr| addr.as_ref() == name)
                || link.name.as_ref() == name
        } else {
            false
        }
    }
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

#[derive(Debug, Clone, Copy)]
struct UserLinkId {
    spawner_id: SpawnerId,
    link_num: usize,
}

impl std::str::FromStr for UserLinkId {
    type Err = InvalidLinkId;

    fn from_str(link_id: &str) -> Result<Self, Self::Err> {
        // Find the spawner and link id numbers (separated by slash)
        let Some((spawner_id, link_num)) = link_id.split_once('/') else {
            return Err(InvalidLinkId::MissingSlash);
        };

        let spawner_id = spawner_id
            .parse()
            .map_err(InvalidLinkId::InvalidSpawnerId)?;
        let link_num = link_num.parse().map_err(InvalidLinkId::InvalidLinkNum)?;

        Ok(UserLinkId {
            spawner_id,
            link_num,
        })
    }
}

impl fmt::Display for UserLinkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.spawner_id, self.link_num)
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

    // create a reference to allow moving into multiple closures below
    let target = &args.target;

    let res = observable_state
        .spawners
        .into_iter()
        .flat_map(|s| {
            let sid = s.id;
            s.driven_links
                .into_iter()
                .filter(move |l| target.matches_link(sid, l))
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
