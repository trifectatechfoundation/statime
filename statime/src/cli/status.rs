use std::{
    fmt,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Args, ValueEnum};
use tokio::runtime::Builder;

use crate::daemon::{Config, ObservableState};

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

pub fn run(config: Option<&Path>, format: Format) -> std::io::Result<ExitCode> {
    let config = Config::from_args(config.as_ref(), false, vec![], vec![]);

    if let Err(ref e) = config {
        println!("Warning: Unable to load configuration file: {e}");
    }

    let config = config.unwrap_or_default();

    let observation = config
        .observability
        .observation_path
        .unwrap_or_else(|| PathBuf::from("/var/run/statime/observe"));

    Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async { print_state(format, observation).await })
}

async fn print_state(print: Format, observe_socket: PathBuf) -> Result<ExitCode, std::io::Error> {
    let mut stream = match tokio::net::UnixStream::connect(&observe_socket).await {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!("Could not open socket at {}: {e}", observe_socket.display(),);
            return Ok(ExitCode::FAILURE);
        }
    };

    let mut msg = Vec::with_capacity(16 * 1024);
    let mut output =
        match crate::daemon::sockets::read_json::<ObservableState>(&mut stream, &mut msg).await {
            Ok(output) => output,
            Err(e) => {
                eprintln!("Failed to read state from observation socket: {e}");

                return Ok(ExitCode::FAILURE);
            }
        };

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

                return Ok(ExitCode::FAILURE);
            }

            println!("{buf}");
        }
    }

    Ok(ExitCode::SUCCESS)
}

#[expect(
    clippy::too_many_lines,
    reason = "Function is straightforward and easier to deal with as a whole"
)]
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
    if !output.servers.is_empty() {
        println!();
        println!();
        println!("Servers:");
    }
    for server in &output.servers {
        println!();
        match server {
            crate::daemon::observer::ObservableServerState::Ntp {
                address,
                received_packets,
                accepted_packets,
                denied_packets,
                ignored_packets,
                rate_limited_packets,
                response_send_errors,
                nts_received_packets,
                nts_accepted_packets,
                nts_denied_packets,
                nts_rate_limited_packets,
                nts_nak_packets,
            } => {
                println!("NTP: {}", address);
                println!("\tReceived\t\t{}", received_packets);
                println!("\tAccepted\t\t{}", accepted_packets);
                println!("\tDenied\t\t\t{}", denied_packets);
                println!("\tIgnored\t\t\t{}", ignored_packets);
                println!("\tResponse send errors\t{}", response_send_errors);
                println!("\tNTS NAK\t\t\t{}", nts_nak_packets);
                println!("\tRate limited\t\t{}", rate_limited_packets);
                println!("\tNTS Received\t\t{}", nts_received_packets);
                println!("\tNTS Accepted\t\t{}", nts_accepted_packets);
                println!("\tNTS Denied\t\t{}", nts_denied_packets);
                println!("\tNTS Rate limited\t{}", nts_rate_limited_packets);
            }
            crate::daemon::observer::ObservableServerState::Ntske {
                address,
                requests,
                success,
                incompatible,
                error,
                timeout,
            } => {
                println!("NTS-KE: {}", address);
                println!("\tRequests\t\t{}", requests);
                println!("\tSuccesfully handled\t{}", success);
                println!("\tIncompatible\t\t{}", incompatible);
                println!("\tErrors\t\t\t{}", error);
                println!("\tTimeouts\t\t{}", timeout);
            }
            crate::daemon::observer::ObservableServerState::Csptp {
                received_packets,
                accepted_packets,
                ignored_packets,
                partial_responses,
                internal_errors,
                send_errors,
            } => {
                println!("CSPTP");
                println!("\tReceived\t\t{}", received_packets);
                println!("\tAccepted\t\t{}", accepted_packets);
                println!("\tIgnored\t\t\t{}", ignored_packets);
                println!("\tResponse send errors\t{}", send_errors);
                println!("\tPartial responses\t{}", partial_responses);
                println!("\tInternal errors\t\t{}", internal_errors);
            }
            crate::daemon::observer::ObservableServerState::None => {}
        }
        println!();
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, os::unix::prelude::PermissionsExt};

    use statime_ntp::NtpSnapshot;

    use crate::{
        daemon::{
            config::ObservabilityConfig,
            observer::ProgramData,
            sockets::{create_unix_socket_with_permissions, write_json},
        },
        test::alloc_port,
    };

    use super::*;

    async fn write_socket_helper<T: serde::Serialize>(
        command: Format,
        value: T,
    ) -> std::io::Result<Result<ExitCode, std::io::Error>> {
        let config: ObservabilityConfig = ObservabilityConfig::default();

        // be careful with copying: tests run concurrently and should use a unique socket name!
        let path = std::env::temp_dir().join(format!("ntp-test-stream-{}", alloc_port()));
        if path.exists() {
            std::fs::remove_file(&path).unwrap();
        }

        let permissions: std::fs::Permissions =
            PermissionsExt::from_mode(config.observation_permissions);

        let sources_listener = create_unix_socket_with_permissions(&path, permissions)?;

        let fut = super::print_state(command, path);
        let handle = tokio::spawn(fut);

        let (mut stream, _addr) = sources_listener.accept().await?;
        write_json(&mut stream, &value).await?;

        let result = handle.await.unwrap();

        Ok(result)
    }

    #[tokio::test]
    async fn test_control_socket_source() -> std::io::Result<()> {
        let value = ObservableState {
            program: ProgramData::default(),
            servers: vec![],
            spawners: vec![],
            clocks: HashMap::new(),
            global_ntp: NtpSnapshot::default(),
        };
        let result = write_socket_helper(Format::Plain, value).await?;

        assert_eq!(
            format!("{:?}", result.unwrap()),
            format!("{:?}", ExitCode::SUCCESS)
        );

        Ok(())
    }

    #[tokio::test]
    async fn test_control_socket_prometheus() -> std::io::Result<()> {
        let value = ObservableState {
            program: ProgramData::default(),
            servers: vec![],
            spawners: vec![],
            clocks: HashMap::new(),
            global_ntp: NtpSnapshot::default(),
        };
        let result = write_socket_helper(Format::Prometheus, value).await?;

        assert_eq!(
            format!("{:?}", result.unwrap()),
            format!("{:?}", ExitCode::SUCCESS)
        );

        Ok(())
    }

    #[tokio::test]
    async fn test_control_socket_source_invalid_input() -> std::io::Result<()> {
        let value = 42u32;
        let result = write_socket_helper(Format::Plain, value).await?;

        assert_eq!(
            format!("{:?}", result.unwrap()),
            format!("{:?}", ExitCode::FAILURE)
        );

        Ok(())
    }
}
