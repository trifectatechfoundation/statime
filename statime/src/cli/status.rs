use std::{fmt, path::Path, process::ExitCode};

use clap::{Args, ValueEnum};

use crate::{cli::util::observe, daemon::ObservableState};

#[derive(Debug, Args)]
pub struct StatusArgs {
    /// Output format for the current status
    #[arg(default_value_t, long, short)]
    pub format: Format,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default, ValueEnum)]
pub enum Format {
    /// Plaintext format
    #[default]
    Plain,

    /// Prometheus style metrics
    Prometheus,
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Format::Plain => write!(f, "plain"),
            Format::Prometheus => write!(f, "prometheus"),
        }
    }
}

pub async fn run(config: Option<&Path>, format: Format) -> Result<(), ExitCode> {
    print_state(format, observe(config).await?)
}

fn print_state(print: Format, mut output: ObservableState) -> Result<(), ExitCode> {
    match print {
        Format::Plain => {
            // Sort sources by address and then id (to deal with pools), servers just by address
            output.spawners.sort_by_cached_key(|s| s.name.clone());
            output
                .spawners
                .iter_mut()
                .for_each(|spawner| spawner.driven_links.sort_by_cached_key(|l| l.name.clone()));
            output.servers.sort_by_cached_key(|s| match s {
                crate::daemon::observer::ObservableServerState::Ntp { address, .. }
                | crate::daemon::observer::ObservableServerState::Ntske { address, .. } => {
                    Some(*address)
                }
                crate::daemon::observer::ObservableServerState::Csptp { .. }
                | crate::daemon::observer::ObservableServerState::None => None,
            });
            print_state_plain(&output);
        }
        Format::Prometheus => {
            let mut buf = String::new();
            if let Err(e) = crate::metrics::format_state(&mut buf, &output) {
                eprintln!("Failed to encode prometheus data: {e}");

                return Err(ExitCode::FAILURE);
            }

            println!("{buf}");
        }
    }

    Ok(())
}

fn print_state_plain(output: &ObservableState) {
    if let Some(sysclock) = output.clocks.get("system") {
        println!("Synchronization status:");
        println!(
            "\tDispersion:\t{:.6}s",
            sysclock.uncertainty(output.program.now).as_seconds()
        );
        println!("\tDelay:\t\t{:.6}s", sysclock.root_delay.as_seconds());
        println!("\tStratum:\t{}", output.global_ntp.stratum);
        println!();
        println!();
    }
    println!("Sources:");
    for link in output
        .spawners
        .iter()
        .flat_map(|spawner| spawner.driven_links.iter())
    {
        println!();
        if let Some(network_address) = &link.network_address {
            println!(
                "{}: {} {} ({})",
                link.source_type, link.name, network_address, link.link_id
            );
        } else {
            println!("{}: {} ({})", link.source_type, link.name, link.link_id);
        }
        println!("\tOffset:\t\t\t{:+.6}", link.offset.as_seconds());
        if let Some(delay) = link.delay {
            println!("\tDelay:\t\t\t{:.6}", delay.as_seconds());
        }

        if let Some(request_interval) = link.request_interval {
            println!(
                "\tRequest interval:\t\t{:.0}s",
                request_interval.as_secs_f64(),
            );
        }

        if let Some(last_measurement) = link.last_measurement {
            println!(
                "\tTime since last measurement: {:.0}s",
                (output.program.now - last_measurement).as_seconds()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use statime_ntp::NtpSnapshot;

    use crate::daemon::observer::ProgramData;

    use super::*;

    #[tokio::test]
    async fn test_print_plain() -> std::io::Result<()> {
        let value = ObservableState {
            program: ProgramData::default(),
            servers: vec![],
            spawners: vec![],
            clocks: HashMap::new(),
            global_ntp: NtpSnapshot::default(),
        };
        let result = print_state(Format::Plain, value);

        assert!(result.is_ok());

        Ok(())
    }

    #[tokio::test]
    async fn test_print_prometheus() -> std::io::Result<()> {
        let value = ObservableState {
            program: ProgramData::default(),
            servers: vec![],
            spawners: vec![],
            clocks: HashMap::new(),
            global_ntp: NtpSnapshot::default(),
        };
        let result = print_state(Format::Prometheus, value);

        assert!(result.is_ok());

        Ok(())
    }
}
