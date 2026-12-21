use std::{path::Path, process::ExitCode};

use crate::{
    cli::util::observe,
    daemon::{ObservableState, observer::ObservableDrivenLink},
};

pub async fn run(config: Option<&Path>) -> Result<(), ExitCode> {
    print_spawners(observe(config).await?);

    Ok(())
}

fn print_spawners(output: ObservableState) {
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
