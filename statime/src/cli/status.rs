use std::{path::Path, process::ExitCode};

use clap::Args;

use crate::cli::util::observe;

#[derive(Debug, Args)]
pub struct StatusArgs {}

pub async fn run(config: Option<&Path>, _args: StatusArgs) -> Result<(), ExitCode> {
    let mut output = observe(config).await?;

    // Sort sources by address and then id (to deal with pools), servers just by address
    output.spawners.sort_by_cached_key(|s| s.name.clone());
    output
        .spawners
        .iter_mut()
        .for_each(|spawner| spawner.driven_links.sort_by_cached_key(|l| l.name.clone()));

    if let Some(sysclock) = output.clocks.get("system") {
        println!("Synchronization status:");
        println!(
            "Offset:\t\t{:+.3}±{:.3}",
            sysclock.offset,
            sysclock.uncertainty(output.program.now)
        );
        println!("Delay:\t\t {:.3}", sysclock.root_delay);
        println!("NTP Stratum:\t {}", output.global_ntp.stratum);
        Ok(())
    } else {
        eprintln!("Cannot get status of system clock.");
        Err(ExitCode::FAILURE)
    }
}
