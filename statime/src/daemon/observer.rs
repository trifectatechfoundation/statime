use crate::daemon::Config;
use crate::daemon::config::{
    NetworkAddress, NtpNtsSourceConfig, NtpSourceConfig, ObservabilityConfig,
};
use crate::daemon::spawn::SpawnerId;
use crate::daemon::spawn::ntp::NtpSpawner;
use crate::daemon::spawn::ntp_nts::NtpNtsSpawner;
use crate::daemon::system::System;

use super::sockets::create_unix_socket_with_permissions;
use libc::{ECONNABORTED, EMFILE, ENFILE, ENOBUFS, ENOMEM};
use statime_algo::{LinkConfig, TrackedLinkConfig};
use statime_base::{Clock, LinkId, StdController, TAI, TimeSnapshot, Timestamp};
use statime_config::{ConfigPath, Configurable, PartialValue, Setting};
use statime_ntp::NtpSnapshot;
use std::borrow::Cow;
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;
use std::{net::SocketAddr, time::Instant};
use tokio::io::AsyncReadExt;
use tracing::{Instrument, Span, debug, error, instrument, trace, warn};

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct ObservableState {
    pub program: ProgramData,
    pub servers: Vec<ObservableServerState>,
    pub spawners: Vec<ObservableSpawnerState>,
    pub clocks: HashMap<String, TimeSnapshot>,
    pub global_ntp: NtpSnapshot,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProgramData {
    pub version: String,
    pub build_commit: String,
    pub build_commit_date: String,
    pub uptime_seconds: f64,
    pub now: Timestamp<TAI>,
}

impl ProgramData {
    pub fn with_dynamics(uptime_seconds: f64, now: Timestamp<TAI>) -> ProgramData {
        ProgramData {
            uptime_seconds,
            now,
            ..Default::default()
        }
    }
}

impl Default for ProgramData {
    fn default() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            build_commit: env!("STATIME_GIT_REV").to_owned(),
            build_commit_date: env!("STATIME_GIT_DATE").to_owned(),
            uptime_seconds: 0.0,
            now: Timestamp::from_seconds_nanos_since_unix_epoch(0, 0),
        }
    }
}

const REQUEST_LIMIT: u64 = 4096;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ObservableServerState {
    Ntp {
        address: SocketAddr,
        received_packets: u64,
        accepted_packets: u64,
        denied_packets: u64,
        ignored_packets: u64,
        rate_limited_packets: u64,
        response_send_errors: u64,
        nts_received_packets: u64,
        nts_accepted_packets: u64,
        nts_denied_packets: u64,
        nts_rate_limited_packets: u64,
        nts_nak_packets: u64,
    },
    Ntske {
        address: SocketAddr,
        requests: u64,
        success: u64,
        incompatible: u64,
        error: u64,
        timeout: u64,
    },
    Csptp {
        received_packets: u64,
        accepted_packets: u64,
        ignored_packets: u64,
        partial_responses: u64,
        internal_errors: u64,
        send_errors: u64,
    },
    None,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ObservableSpawnerState {
    pub id: SpawnerId,
    pub kind: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub desired_links: usize,
    pub spawn_state: String,
    pub current_timeout: Duration,
    pub last_spawn: Duration,
    pub driven_links: Vec<ObservableDrivenLink>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ObservableDrivenLink {
    pub link_id: LinkId,
    pub source_type: String,
    pub name: Cow<'static, str>,
    pub network_address: Option<Cow<'static, str>>,
    pub offset: statime_base::Duration,
    pub delay: Option<statime_base::Duration>,
    pub active: bool,
    pub last_request: Option<Timestamp<TAI>>,
    pub last_measurement: Option<Timestamp<TAI>>,
    pub request_interval: Option<core::time::Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlRequest {
    Observe,
    DeleteLink(LinkId),
    DeleteSpawner(SpawnerId),
    CreateNtpSpawner {
        address: NetworkAddress,
        iburst: bool,
    },
    CreateNtpNtsSpawner {
        address: NetworkAddress,
        iburst: bool,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ControlResponse {
    Ok,
    Observed(Box<ObservableState>),
}

#[instrument(level = tracing::Level::ERROR, skip_all, name = "Observer", fields(path = debug(config.observability.observation_path.clone())))]
pub fn spawn<
    C: 'static + Clock<TAI> + Send,
    TimeController: StdController + Send + Sync + 'static,
>(
    config: Config,
    system: Arc<System<TimeController>>,
    clock: C,
) where
    Arc<System<TimeController>>: Send,
    TimeController::LinkConfig: From<LinkConfig>,
    TimeController::TrackedLinkConfig: From<TrackedLinkConfig>,
    TimeController::Link<Arc<TimeController>>: Send + Sync + 'static,
{
    let config_clone = config.observability.clone();
    let system_clone = system.clone();
    let start_time = Instant::now();
    let observe_clock = clock.clone();
    tokio::spawn(
        (async move {
            let result = observer(config_clone, system_clone, observe_clock, start_time).await;
            if let Err(ref e) = result {
                warn!("Abnormal termination of the state observer: {e}");
                warn!("The state observer will not be available");
            }
            result
        })
        .instrument(Span::current()),
    );
    tokio::spawn(
        (async move {
            let result = controller(config, system, clock, start_time).await;
            if let Err(ref e) = result {
                warn!("Abnormal termination of control socket: {e}");
                warn!("Control socket will not be availabe");
            }
            result
        })
        .instrument(Span::current()),
    );
}

async fn controller<
    C: 'static + Clock<TAI> + Send,
    TimeController: StdController + Send + Sync + 'static,
>(
    config: Config,
    system: Arc<System<TimeController>>,
    clock: C,
    start_time: Instant,
) -> std::io::Result<()>
where
    Arc<System<TimeController>>: Send,
    TimeController::LinkConfig: From<LinkConfig>,
    TimeController::TrackedLinkConfig: From<TrackedLinkConfig>,
    TimeController::Link<Arc<TimeController>>: Send + Sync + 'static,
{
    let timeout = std::time::Duration::from_millis(500);
    let config = Arc::new(config);

    let Some(path) = config.observability.control_path.clone() else {
        return Ok(());
    };

    let permissions: std::fs::Permissions =
        PermissionsExt::from_mode(config.observability.control_permissions);

    let control_listener = create_unix_socket_with_permissions(&path, permissions)?;

    loop {
        let (mut stream, _addr) = match control_listener.accept().await {
            Ok(a) => a,
            Err(e) if matches!(e.raw_os_error(), Some(ECONNABORTED)) => {
                debug!("Unexpectedly closed unix socket: {e}");
                continue;
            }
            Err(e) if matches!(e.raw_os_error(), Some(ENFILE | EMFILE | ENOMEM | ENOBUFS)) => {
                error!(
                    "Not enough resources available to accept incoming observability socket: {e}"
                );
                tokio::time::sleep(timeout).await;
                continue;
            }
            Err(e) => {
                error!("Could not accept connection due to unexpected problem: {e}");
                return Err(e);
            }
        };

        let config = config.clone();
        let system = system.clone();
        let clock = clock.clone();
        let fut =
            async move { handle_request(&mut stream, system, config, clock, start_time).await };

        tokio::spawn(async move {
            match tokio::time::timeout(timeout, fut).await {
                Err(_) => debug!("Handling control requests timed out"),
                Ok(Err(err)) => warn!("error handling connection: {err}"),
                Ok(_) => trace!("Handled control request"),
            }
        });
    }
}

async fn handle_request<
    C: 'static + Clock<TAI> + Send,
    TimeController: StdController + Send + Sync,
>(
    stream: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    system: Arc<System<TimeController>>,
    config: Arc<Config>,
    clock: C,
    start_time: Instant,
) -> std::io::Result<()>
where
    TimeController::LinkConfig: From<LinkConfig>,
    TimeController::TrackedLinkConfig: From<TrackedLinkConfig>,
    TimeController::Link<Arc<TimeController>>: Send + Sync + 'static,
{
    let mut request = vec![];
    let request: ControlRequest =
        crate::daemon::sockets::read_json(&mut stream.take(REQUEST_LIMIT), &mut request).await?;

    let response = match request {
        ControlRequest::Observe => ControlResponse::Observed(Box::new(ObservableState {
            program: ProgramData::with_dynamics(
                start_time.elapsed().as_secs_f64(),
                clock.now().expect("Unable to get current time"),
            ),
            servers: system.servers(),
            spawners: system.spawners(),
            clocks: system.clocks(),
            global_ntp: system.ntp_state(),
        })),
        ControlRequest::DeleteLink(id) => {
            system.remove_link(id);
            trace!("Handled request to delete link {:?}", id);
            ControlResponse::Ok
        }
        ControlRequest::DeleteSpawner(id) => {
            system.remove_spawner(id);
            trace!("Handled request to delete spawner {:?}", id);
            ControlResponse::Ok
        }
        #[expect(
            clippy::field_reassign_with_default,
            reason = "Field-by-field initialization is not yet possible because we can't name the type in that context. See also https://github.com/rust-lang/rust/issues/86935"
        )]
        ControlRequest::CreateNtpSpawner { address, iburst } => {
            let mut source_config = <NtpSourceConfig as Configurable>::Partial::default();
            source_config.address = Setting::value(address);
            source_config.iburst = Setting::value(iburst);
            source_config.apply_defaults();
            let source_config = match source_config.resolve(&mut ConfigPath::root()) {
                Ok(v) => v,
                Err(error) => {
                    // This should never happen, and we do want to surface this happening.
                    error!(
                        "Internal error: failed to create spawner configuration for dynamic source: {error}"
                    );
                    return Ok(());
                }
            };

            system.add_spawner(Box::new(NtpSpawner::new(
                source_config.generate_spawner_config(&config),
            )));
            ControlResponse::Ok
        }
        #[expect(
            clippy::field_reassign_with_default,
            reason = "Field-by-field initialization is not yet possible because we can't name the type in that context. See also https://github.com/rust-lang/rust/issues/86935"
        )]
        ControlRequest::CreateNtpNtsSpawner { address, iburst } => {
            let mut source_config = <NtpNtsSourceConfig as Configurable>::Partial::default();
            source_config.address = Setting::value(address);
            source_config.iburst = Setting::value(iburst);
            source_config.apply_defaults();
            let source_config = match source_config.resolve(&mut ConfigPath::root()) {
                Ok(v) => v,
                Err(error) => {
                    // This should never happen, and we do want to surface this happening.
                    error!(
                        "Internal error: failed to create spawner configuration for dynamic source: {error}"
                    );
                    // Return ok to avoid the double error message.
                    return Ok(());
                }
            };

            let spawner_config = match source_config.generate_spawner_config(&config) {
                Ok(v) => v,
                Err(error) => {
                    // This should never happen as we don't mess with any of the certificates, so we want to surface this happening.
                    error!(
                        "Internal error: failed to create spawner configuration for dynamic source: {error}"
                    );
                    // Return ok to avoid the double error message.
                    return Ok(());
                }
            };

            let spawner = match NtpNtsSpawner::new(spawner_config) {
                Ok(v) => Box::new(v),
                Err(error) => {
                    // This should never happen as we don't mess with any of the certificates, so we want to surface this happening.
                    error!("Internal error: failed to create spawner for dynamic source: {error}");
                    // Return ok to avoid the double error message.
                    return Ok(());
                }
            };

            system.add_spawner(spawner);
            ControlResponse::Ok
        }
    };

    crate::daemon::sockets::write_json(stream, &response).await?;

    Ok(())
}

async fn observer<
    C: 'static + Clock<TAI> + Send,
    TimeController: StdController + Send + Sync + 'static,
>(
    config: ObservabilityConfig,
    system: Arc<System<TimeController>>,
    clock: C,
    start_time: Instant,
) -> std::io::Result<()>
where
    Arc<System<TimeController>>: Send,
{
    let timeout = std::time::Duration::from_millis(500);

    let Some(path) = config.observation_path else {
        return Ok(());
    };

    // this binary needs to run as root to be able to adjust the system clock.
    // by default, the socket inherits root permissions, but the client should not need
    // elevated permissions to read from the socket. So we explicitly set the permissions
    let permissions: std::fs::Permissions =
        PermissionsExt::from_mode(config.observation_permissions);

    let observe_listener = create_unix_socket_with_permissions(&path, permissions)?;
    let observe_permits = Arc::new(tokio::sync::Semaphore::new(8));

    loop {
        let permit = observe_permits
            .clone()
            .acquire_owned()
            .await
            .expect("Semaphore for observability was unexpectedly closed");
        let (mut stream, _addr) = match observe_listener.accept().await {
            Ok(a) => a,
            Err(e) if matches!(e.raw_os_error(), Some(ECONNABORTED)) => {
                debug!("Unexpectedly closed unix socket: {e}");
                continue;
            }
            Err(e) if matches!(e.raw_os_error(), Some(ENFILE | EMFILE | ENOMEM | ENOBUFS)) => {
                error!(
                    "Not enough resources available to accept incoming observability socket: {e}"
                );
                tokio::time::sleep(timeout).await;
                continue;
            }
            Err(e) => {
                error!("Could not accept connection due to unexpected problem: {e}");
                return Err(e);
            }
        };

        let clock = clock.clone();
        let system = system.clone();
        let fut = async move { handle_connection(&mut stream, start_time, clock, system).await };

        tokio::spawn(async move {
            match tokio::time::timeout(timeout, fut).await {
                Err(_) => debug!("Returning observability records timed out"),
                Ok(Err(err)) => warn!("error handling connection: {err}"),
                Ok(_) => trace!("Returned observability records to connection"),
            }
            drop(permit);
        });
    }
}

async fn handle_connection<
    C: 'static + Clock<TAI> + Send,
    TimeController: StdController + Send + Sync,
>(
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    start_time: Instant,
    clock: C,
    system: Arc<System<TimeController>>,
) -> std::io::Result<()> {
    let observe = ObservableState {
        program: ProgramData::with_dynamics(
            start_time.elapsed().as_secs_f64(),
            clock.now().expect("Unable to get current time"),
        ),
        servers: system.servers(),
        spawners: system.spawners(),
        clocks: system.clocks(),
        global_ntp: system.ntp_state(),
    };
    super::sockets::write_json(stream, &observe).await?;

    Ok(())
}
