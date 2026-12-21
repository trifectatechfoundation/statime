use std::{path::Path, process::ExitCode};

use clap::{Args, Subcommand};

use crate::cli::util::observe;

#[derive(Debug, Args)]
pub struct ServerArgs {
    #[command(subcommand)]
    command: Option<ServerCommand>,
}

#[derive(Debug, Args)]
pub struct ListArgs {}

#[derive(Debug, Subcommand)]
enum ServerCommand {
    /// List the servers
    List(ListArgs),
}

pub async fn run(config: Option<&Path>, args: ServerArgs) -> Result<(), ExitCode> {
    match args.command {
        Some(ServerCommand::List(args)) => run_list(config, args).await,
        None => Ok(()),
    }
}

async fn run_list(config: Option<&Path>, _args: ListArgs) -> Result<(), ExitCode> {
    let mut output = observe(config).await?;
    output.servers.sort_by_cached_key(|s| match s {
        crate::daemon::observer::ObservableServerState::Ntp { address, .. }
        | crate::daemon::observer::ObservableServerState::Ntske { address, .. } => Some(*address),
        crate::daemon::observer::ObservableServerState::Csptp { .. }
        | crate::daemon::observer::ObservableServerState::None => None,
    });

    let mut first = true;

    for server in &output.servers {
        if first {
            first = false;
        } else {
            println!();
        }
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
    }

    Ok(())
}
