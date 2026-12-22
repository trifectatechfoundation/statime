use std::{path::Path, process::ExitCode};

use clap::Args;
use serde::Serialize;
use statime_base::TimeSnapshot;

use crate::{cli::util::observe, daemon::ObservableState};

#[derive(Debug, Args)]
pub struct StatusArgs {
    /// Output as json
    #[arg(long)]
    json: bool,
}

pub async fn run(config: Option<&Path>, args: StatusArgs) -> Result<(), ExitCode> {
    let mut output = observe(config).await?;

    // Sort sources by address and then id (to deal with pools), servers just by address
    output.spawners.sort_by_cached_key(|s| s.name.clone());
    output
        .spawners
        .iter_mut()
        .for_each(|spawner| spawner.driven_links.sort_by_cached_key(|l| l.name.clone()));

    if let Some(sysclock) = output.clocks.get("system") {
        if args.json {
            print_json(&output, sysclock)
        } else {
            print_plain(&output, sysclock);
            Ok(())
        }
    } else {
        eprintln!("Cannot get status of system clock.");
        Err(ExitCode::FAILURE)
    }
}

fn print_plain(output: &ObservableState, sysclock: &TimeSnapshot) {
    println!("Synchronization status:");
    println!(
        "Offset:\t\t{:+.3}±{:.3}",
        sysclock.offset,
        sysclock.uncertainty(output.program.now)
    );
    println!("Delay:\t\t {:.3}", sysclock.root_delay);
    println!("NTP Stratum:\t {}", output.global_ntp.stratum);
}

fn print_json(output: &ObservableState, sysclock: &TimeSnapshot) -> Result<(), ExitCode> {
    #[derive(Serialize)]
    struct SysclockJson {
        offset_s: f64,
        offset_uncertainty_s: f64,
        delay_s: f64,
        stratum: u8,
    }

    let sysclock = SysclockJson {
        offset_s: sysclock.offset.as_seconds(),
        offset_uncertainty_s: sysclock.uncertainty(output.program.now).as_seconds(),
        delay_s: sysclock.root_delay.as_seconds(),
        stratum: output.global_ntp.stratum,
    };

    if let Err(e) = serde_json::to_writer_pretty(std::io::stdout(), &sysclock) {
        eprintln!("Internal error: Could not serialize spawner list to json: {e}");
        return Err(ExitCode::FAILURE);
    }

    println!();

    Ok(())
}
