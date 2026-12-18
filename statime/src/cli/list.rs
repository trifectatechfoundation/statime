use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use tokio::runtime::Builder;

use crate::daemon::{Config, ObservableState, observer::ObservableDrivenLink};

pub fn run(config: Option<&Path>) -> std::io::Result<ExitCode> {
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
        .block_on(async { print_spawners(observation).await })
}

async fn print_spawners(observe_socket: PathBuf) -> Result<ExitCode, std::io::Error> {
    let mut stream = match tokio::net::UnixStream::connect(&observe_socket).await {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!("Could not open socket at {}: {e}", observe_socket.display(),);
            return Ok(ExitCode::FAILURE);
        }
    };

    let mut msg = Vec::with_capacity(16 * 1024);
    let output =
        match crate::daemon::sockets::read_json::<ObservableState>(&mut stream, &mut msg).await {
            Ok(output) => output,
            Err(e) => {
                eprintln!("Failed to read state from observation socket: {e}");

                return Ok(ExitCode::FAILURE);
            }
        };

    for spawner in output.spawners {
        let link_info = if spawner.desired_links > 1 {
            &format!(" {}/{}", spawner.driven_links.len(), spawner.desired_links)
        } else {
            ""
        };
        println!(
            "{}. {}{}: {}",
            spawner.id, spawner.kind, link_info, spawner.name
        );
        for link in spawner.driven_links {
            print_link(&link);
        }
        println!();
    }

    Ok(ExitCode::SUCCESS)
}

fn print_link(link: &ObservableDrivenLink) {
    println!(
        "{} ({})",
        link.network_address.as_ref().unwrap_or(&link.name),
        if link.active { "Active" } else { "Inactive" }
    );
    println!("\tOffset:\t\t{:+.6}", link.offset);
    println!(
        "\tDelay:\t\t±{:.6}",
        link.delay.unwrap_or(statime_base::Duration::ZERO)
    );
    println!(
        "\tPoll interval:\t{:.6?}",
        link.request_interval.unwrap_or(core::time::Duration::ZERO)
    );
}
