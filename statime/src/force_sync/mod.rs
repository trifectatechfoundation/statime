use std::{
    fmt::Write as _,
    io::{IsTerminal, Write as _},
    path::Path,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

use algorithm::SingleShotController;
use clock_steering::unix::UnixClock;
use statime_base::{Clock, ClockId, Duration, TAI};
use statime_config::Positive;
use tokio::runtime::Builder;

use crate::daemon::{
    clock::NtpClockWrapper,
    config::{self, SourceConfig},
    initialize_logging_parse_config,
    spawn::{
        ntp::NtpSpawner, ntp_nts::NtpNtsSpawner, ntp_nts_pool::NtpNtsPoolSpawner,
        ntp_pool::NtpPoolSpawner, sock::SockSpawner,
    },
    system::{System, SystemConfig},
    tracing::LogLevel,
};

mod algorithm;

#[expect(
    clippy::cast_precision_loss,
    reason = "Cast is for display purposes, in which the loss of precision is fine."
)]
fn human_readable_duration(abs_offset: f64) -> String {
    let mut offset = abs_offset;
    let mut res = String::new();
    if offset >= 86400.0 {
        let days = (offset / 86400.0).floor() as u64;
        offset -= days as f64 * 86400.0;
        let _ = write!(res, "{days} day(s) ");
    }
    if offset >= 3600.0 {
        let hours = (offset / 3600.0).floor() as u64;
        offset -= hours as f64 * 3600.0;
        let _ = write!(res, "{hours} hour(s) ");
    }
    if offset >= 60.0 {
        let minutes = (offset / 60.0).floor() as u64;
        offset -= minutes as f64 * 60.0;
        let _ = write!(res, "{minutes} minute(s) ");
    }
    if offset >= 1.0 {
        let _ = write!(res, "{offset:.0} second(s)");
    }
    res
}

fn try_date_display(offset: Duration) -> Option<String> {
    let time = SystemTime::now();
    let since_epoch = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let ts = if offset < Duration::ZERO {
        since_epoch - ((-offset.as_seconds()) as u64)
    } else {
        since_epoch + ((offset.as_seconds()) as u64)
    };

    std::process::Command::new("date")
        .arg("-d")
        .arg(format!("@{ts}"))
        .arg("+%c")
        .output()
        .ok()
        .and_then(|output| {
            if output.status.success() {
                Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
            } else {
                None
            }
        })
}

impl<C: Clock<TAI>> SingleShotController<C> {
    fn offer_clock_change(&self, offset: Duration) {
        let offset_ms = offset.as_seconds();
        if offset.abs() < Duration::from_seconds_nanos(1, 0) {
            println!("Your clock is already within 1s of the correct time");
            return;
        }

        if let Some(s) = try_date_display(Duration::ZERO) {
            println!("The current local time is: {s}");
        }

        if let Some(s) = try_date_display(offset) {
            println!("It looks like the time should be: {s}");
        }

        if offset < Duration::ZERO {
            println!(
                "It looks like your clock is ahead by {}",
                human_readable_duration(-offset_ms)
            );
        } else {
            println!(
                "It looks like your clock is behind by {}",
                human_readable_duration(offset_ms)
            );
        }
        println!("Please validate externally that this offset is correct");
        print!("Do you want to update your local clock? [y/N] ");
        std::io::stdout().flush().unwrap();
        let mut input = String::new();
        std::io::stdin().read_line(&mut input).unwrap();
        if input.trim().to_lowercase() == "y" || input.trim().to_lowercase() == "yes" {
            match self.clock.step_clock(offset) {
                Ok(_) => println!("Time updated successfully"),
                Err(_) => println!("Could not update clock, do you have the right permissions?"),
            }
        } else {
            println!("Time not updated");
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "function is relatively straightforward and has no easy extractions"
)]
pub(crate) fn force_sync(config: Option<&Path>) -> std::io::Result<ExitCode> {
    let (config, _) = initialize_logging_parse_config(
        Some(LogLevel::Warn),
        config,
        false,
        crate::daemon::Application::Ctl,
    );

    // Warn/error if the config is unreasonable. We do this after finishing
    // tracing setup to ensure logging is fully configured.
    config.check();

    if !std::io::stdin().is_terminal() {
        eprintln!("This command must be run interactively");
        return Ok(ExitCode::FAILURE);
    }

    println!("Determining current time...");

    Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            // Count number of sources
            let mut total_sources = 0;
            for source in &config.sources {
                match source {
                    SourceConfig::ChronySock(_)
                    | SourceConfig::NtpServer(_)
                    | SourceConfig::NtpNtsServer(_) => total_sources += 1,
                    #[cfg(target_os = "linux")]
                    SourceConfig::Csptp(_) => total_sources += 1,
                    #[cfg(feature = "pps")]
                    SourceConfig::Pps(_) => {} // PPS sources don't count
                    SourceConfig::NtpPool(cfg) => total_sources += cfg.count,
                    SourceConfig::NtpNtsPool(cfg) => total_sources += cfg.count,
                }
            }

            let clock = NtpClockWrapper::new_utc(UnixClock::CLOCK_REALTIME);
            let controller = SingleShotController::new(
                clock.clone(),
                config
                    .filter
                    .minimum_agreeing_sources
                    .map_or(1, Positive::into_inner),
                total_sources,
            );

            let system = System::new(
                clock,
                controller,
                ClockId::new(),
                SystemConfig {
                    minimum_retry_timeout: std::time::Duration::from_secs(1),
                    maximum_retry_timeout: std::time::Duration::from_mins(10),
                },
                config.generate_ntp_config(),
                config.generate_keyset_config(),
                #[cfg(target_os = "linux")]
                config.generate_csptp_config(),
            );

            for source in &config.sources {
                match source {
                    config::SourceConfig::NtpServer(source_config) => {
                        system.add_spawner(Box::new(NtpSpawner::new(
                            source_config.generate_spawner_config(&config),
                        )));
                    }
                    config::SourceConfig::NtpNtsServer(source_config) => {
                        let spawner = match NtpNtsSpawner::new(
                            source_config.generate_spawner_config(&config)?,
                        ) {
                            Ok(spawner) => Box::new(spawner),
                            Err(e) => {
                                tracing::error!(
                                    "Could not spawn ntp source with nts security: {e}"
                                );
                                return Ok(ExitCode::FAILURE);
                            }
                        };
                        system.add_spawner(spawner);
                    }
                    config::SourceConfig::NtpPool(source_config) => {
                        system.add_spawner(Box::new(NtpPoolSpawner::new(
                            source_config.generate_spawner_config(&config),
                        )));
                    }
                    config::SourceConfig::NtpNtsPool(source_config) => {
                        let spawner = match NtpNtsPoolSpawner::new(
                            source_config.generate_spawner_config(&config)?,
                        ) {
                            Ok(spawner) => Box::new(spawner),
                            Err(e) => {
                                tracing::error!(
                                    "Could not spawn ntp pool source with nts security: {e}"
                                );
                                return Ok(ExitCode::FAILURE);
                            }
                        };
                        system.add_spawner(spawner);
                    }
                    config::SourceConfig::ChronySock(source_config) => system.add_spawner(
                        Box::new(SockSpawner::new(source_config.generate_spawner_config())),
                    ),
                    #[cfg(feature = "pps")]
                    config::SourceConfig::Pps(source_config) => {
                        use crate::daemon::spawn::pps::PpsSpawner;

                        system.add_spawner(Box::new(PpsSpawner::new(
                            source_config.generate_spawner_config(),
                        )));
                    }
                    #[cfg(target_os = "linux")]
                    config::SourceConfig::Csptp(source_config) => {
                        use crate::daemon::spawn::csptp::CsptpSpawner;
                        system.add_spawner(Box::new(CsptpSpawner::new(
                            source_config.generate_spawner_config(&config),
                        )));
                    }
                }
            }

            ::tracing::debug!("Configuration loaded, spawning daemon jobs");
            let _ = system.run().await;

            Ok(ExitCode::SUCCESS)
        })
}
