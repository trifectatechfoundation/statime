use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use crate::daemon::{
    Config, ObservableState,
    observer::{ControlRequest, ControlResponse},
};

#[expect(unused)]
fn load_config_with_fallback(config: Option<&Path>) -> Config {
    let config = Config::from_args(config.as_ref(), false, vec![], vec![]);

    if let Err(ref e) = config {
        println!("Warning: Unable to load configuration file: {e}");
    }

    config.unwrap_or_default()
}

#[expect(unused)]
async fn observe(config: Option<&Path>) -> Result<ObservableState, ExitCode> {
    let config = load_config_with_fallback(config);

    let observe_socket = config
        .observability
        .observation_path
        .unwrap_or_else(|| PathBuf::from("/var/run/statime/observe"));

    let mut stream = match tokio::net::UnixStream::connect(&observe_socket).await {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!(
                "Could not open observe socket at {}: {e}",
                observe_socket.display(),
            );
            return Err(ExitCode::FAILURE);
        }
    };

    let mut msg = Vec::with_capacity(16 * 1024);

    Ok(
        match crate::daemon::sockets::read_json::<ObservableState>(&mut stream, &mut msg).await {
            Ok(output) => output,
            Err(e) => {
                eprintln!("Failed to read state from observation socket: {e}");

                return Err(ExitCode::FAILURE);
            }
        },
    )
}

#[expect(unused)]
async fn control(config: Config, command: &ControlRequest) -> Result<ControlResponse, ExitCode> {
    let control_socket = config
        .observability
        .control_path
        .unwrap_or_else(|| PathBuf::from("/var/run/statime/control"));

    let mut stream = match tokio::net::UnixStream::connect(&control_socket).await {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!(
                "Could not open observe socket at {}: {e}",
                control_socket.display(),
            );
            return Err(ExitCode::FAILURE);
        }
    };

    match crate::daemon::sockets::write_json(&mut stream, command).await {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!("Failed to send command to control socket: {e}");

            return Err(ExitCode::FAILURE);
        }
    }

    let mut msg = Vec::with_capacity(16 * 1024);

    Ok(
        match crate::daemon::sockets::read_json::<ControlResponse>(&mut stream, &mut msg).await {
            Ok(output) => output,
            Err(e) => {
                eprintln!("Failed to read response from control socket: {e}");

                return Err(ExitCode::FAILURE);
            }
        },
    )
}
