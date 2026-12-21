use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use tokio::io::AsyncWriteExt;

use crate::daemon::{
    Config, ObservableState,
    observer::{ControlRequest, ControlResponse},
};

pub(crate) struct Optional<T>(pub Option<T>);

impl<T: core::fmt::Display> core::fmt::Display for Optional<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0.as_ref() {
            Some(v) => v.fmt(f),
            None => f.pad(""),
        }
    }
}

pub(crate) fn load_config_with_fallback(config: Option<&Path>) -> Config {
    let config = Config::from_args(config.as_ref(), None, vec![], vec![]);

    if let Err(ref e) = config {
        println!("Warning: Unable to load configuration file: {e}");
    }

    config.unwrap_or_default()
}

pub(crate) async fn observe(config: Option<&Path>) -> Result<ObservableState, ExitCode> {
    let config = load_config_with_fallback(config);

    let observe_socket = config
        .observability
        .observation_path
        .unwrap_or_else(|| PathBuf::from("/var/run/statime/observe"));

    observe_from_socket(observe_socket).await
}

async fn observe_from_socket(observe_socket: PathBuf) -> Result<ObservableState, ExitCode> {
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

pub(crate) async fn observe_from_control(config: &Config) -> Result<ObservableState, ExitCode> {
    if let ControlResponse::Observed(observable_state) =
        control(config, &ControlRequest::Observe).await?
    {
        Ok(*observable_state)
    } else {
        eprintln!("Could not retrieve observable state");
        Err(ExitCode::FAILURE)
    }
}

pub(crate) async fn control(
    config: &Config,
    command: &ControlRequest,
) -> Result<ControlResponse, ExitCode> {
    let control_socket = config
        .observability
        .control_path
        .as_deref()
        .unwrap_or_else(|| Path::new("/var/run/statime/control"));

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

    // shut down from our side to send EOF
    if let Err(e) = stream.shutdown().await {
        eprintln!("Failed to close control socket: {e}");
        return Err(ExitCode::FAILURE);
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

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, os::unix::fs::PermissionsExt, process::ExitCode};

    use statime_ntp::NtpSnapshot;

    use crate::{
        daemon::{
            ObservableState,
            config::ObservabilityConfig,
            observer::ProgramData,
            sockets::{create_unix_socket_with_permissions, write_json},
        },
        test::alloc_port,
    };

    async fn write_socket_helper<T: serde::Serialize>(
        value: &T,
    ) -> std::io::Result<Result<ObservableState, ExitCode>> {
        let config = ObservabilityConfig::default();

        // be careful with copying: tests run concurrently and should use a unique socket name!
        let path = std::env::temp_dir().join(format!("ntp-test-stream-{}", alloc_port()));
        if path.exists() {
            std::fs::remove_file(&path).unwrap();
        }

        let permissions: std::fs::Permissions =
            PermissionsExt::from_mode(config.observation_permissions);

        let sources_listener = create_unix_socket_with_permissions(&path, permissions)?;

        let fut = super::observe_from_socket(path);
        let handle = tokio::spawn(fut);

        let (mut stream, _addr) = sources_listener.accept().await?;
        write_json(&mut stream, value).await?;

        let result = handle.await.unwrap();

        Ok(result)
    }

    #[tokio::test]
    async fn test_socket_correct() -> std::io::Result<()> {
        let value = ObservableState {
            program: ProgramData::default(),
            servers: vec![],
            spawners: vec![],
            clocks: HashMap::new(),
            global_ntp: NtpSnapshot::default(),
        };
        let result = write_socket_helper(&value).await.unwrap();

        assert_eq!(format!("{:?}", result.unwrap()), format!("{:?}", value));

        Ok(())
    }

    #[tokio::test]
    async fn test_socket_incorrect() -> std::io::Result<()> {
        let value = 42u32;
        let result = write_socket_helper(&value).await.unwrap();

        assert_eq!(
            format!("{:?}", result.unwrap_err()),
            format!("{:?}", ExitCode::FAILURE)
        );

        Ok(())
    }
}
