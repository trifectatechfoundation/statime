pub mod exporter;

use statime_base::Duration;

use crate::daemon::{ObservableState, observer::ObservableServerState};

struct Measurement<T> {
    labels: Vec<(&'static str, String)>,
    value: T,
}

impl<T> Measurement<T> {
    fn simple(value: T) -> Vec<Measurement<T>> {
        vec![Measurement {
            labels: vec![],
            value,
        }]
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Unit {
    Seconds,
}

impl Unit {
    fn as_str(self) -> &'static str {
        "seconds"
    }
}

enum MetricType {
    Gauge,
    Counter,
}

impl MetricType {
    fn as_str(&self) -> &str {
        match self {
            MetricType::Gauge => "gauge",
            MetricType::Counter => "counter",
        }
    }
}

fn format_metric<T: std::fmt::Display>(
    w: &mut impl std::fmt::Write,
    name: &str,
    help: &str,
    metric_type: &MetricType,
    unit: Option<Unit>,
    measurements: Vec<Measurement<T>>,
) -> std::fmt::Result {
    let name = if let Some(unit) = unit {
        format!("{}_{}", name, unit.as_str())
    } else {
        name.to_owned()
    };

    // write help text
    writeln!(w, "# HELP {name} {help}.")?;

    // write type
    writeln!(w, "# TYPE {name} {}", metric_type.as_str())?;

    // write unit
    if let Some(unit) = unit {
        writeln!(w, "# UNIT {name} {}", unit.as_str())?;
    }

    // write all the measurements
    for measurement in measurements {
        w.write_str(&name)?;
        if !measurement.labels.is_empty() {
            w.write_str("{")?;

            for (offset, (label, value)) in measurement.labels.iter().enumerate() {
                let value = value
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n");
                write!(w, "{label}=\"{value}\"")?;
                if offset < measurement.labels.len() - 1 {
                    w.write_str(",")?;
                }
            }
            w.write_str("}")?;
        }
        w.write_str(" ")?;
        write!(w, "{}", measurement.value)?;
        w.write_str("\n")?;
    }

    Ok(())
}

macro_rules! collect_clocks {
    ($from: expr, |$ident: ident| $value: expr $(,)?) => {{
        $from
            .clocks
            .iter()
            .map(|(name, $ident)| {
                let labels = vec![("clock", name.clone())];
                let value = $value;
                Measurement { labels, value }
            })
            .collect()
    }};
}

macro_rules! collect_spawners {
    ($from: expr, |$ident: ident| $value: expr $(,)?) => {{
        $from
            .spawners
            .iter()
            .map(|$ident| {
                let labels = vec![
                    ("type", $ident.kind.clone().into_owned()),
                    ("name", $ident.name.clone().into_owned()),
                    ("id", $ident.id.to_string()),
                ];
                let value = $value;
                Measurement { labels, value }
            })
            .collect()
    }};
}

macro_rules! collect_links {
    ($from: expr, |$ident: ident| $value: expr $(,)?) => {{
        $from
            .spawners
            .iter()
            .flat_map(|spawner| spawner.driven_links.iter().map(move |el| (spawner, el)))
            .map(|(spawner, $ident)| {
                let mut labels = vec![
                    ("name", $ident.name.clone().into_owned()),
                    ("id", $ident.link_id.to_string()),
                    ("source_id", spawner.id.to_string()),
                ];
                if let Some(network_address) = $ident.network_address.clone() {
                    labels.push(("network_address", network_address.into_owned()));
                }
                let value = $value;
                Measurement { labels, value }
            })
            .collect()
    }};
}

macro_rules! collect_some_links {
    ($from: expr, |$ident: ident| $value: expr $(,)?) => {{
        $from
            .spawners
            .iter()
            .flat_map(|spawner| spawner.driven_links.iter())
            .filter_map(|$ident| {
                let value = $value;
                value.map(|value| {
                    let labels = vec![];
                    Measurement { labels, value }
                })
            })
            .collect()
    }};
}

macro_rules! collect_ntp_servers {
    ($from: expr, $ident: ident $(,)?) => {{
        $from
            .servers
            .iter()
            .filter_map(|server| {
                if let ObservableServerState::Ntp {
                    address, $ident, ..
                } = server
                {
                    let value = $ident;
                    let labels = vec![("address", address.to_string())];
                    Some(Measurement { labels, value })
                } else {
                    None
                }
            })
            .collect()
    }};
}

macro_rules! collect_ntske_servers {
    ($from: expr, $ident: ident $(,)?) => {{
        $from
            .servers
            .iter()
            .filter_map(|server| {
                if let ObservableServerState::Ntske {
                    address, $ident, ..
                } = server
                {
                    let value = $ident;
                    let labels = vec![("address", address.to_string())];
                    Some(Measurement { labels, value })
                } else {
                    None
                }
            })
            .collect()
    }};
}

// Allow this function to be oversized as it is otherwise straightforward
// and has no reasonable way to be split.
#[expect(clippy::too_many_lines)]
pub fn format_state(w: &mut impl std::fmt::Write, state: &ObservableState) -> std::fmt::Result {
    format_metric(
        w,
        "statime_uptime",
        "Time that the daemon is running",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        vec![Measurement {
            labels: vec![
                ("version", state.program.version.clone()),
                ("build_commit", state.program.build_commit.clone()),
                ("build_commit_date", state.program.build_commit_date.clone()),
            ],
            value: state.program.uptime_seconds,
        }],
    )?;

    format_metric(
        w,
        "statime_accumulated_steps",
        "Accumulated amount of seconds that this clock has jumped",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_clocks!(state, |clock| clock.accumulated_steps.as_seconds()),
    )?;

    format_metric(
        w,
        "statime_accumulated_steps_threshold",
        "Threshold for the accumulated amount of seconds this clock has to jump before the daemon aborts",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_clocks!(state, |clock| clock
            .accumulated_steps_threshold
            .map_or(-1.0, Duration::as_seconds)),
    )?;

    format_metric(
        w,
        "statime_offset",
        "Estimated offset of the current clock",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_clocks!(state, |clock| clock.offset.as_seconds()),
    )?;

    format_metric(
        w,
        "statime_precision",
        "Estimated precision of the current clock",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_clocks!(state, |clock| clock.precision.as_seconds()),
    )?;

    format_metric(
        w,
        "statime_accuracy",
        "Estimated accuracy of the current clock",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_clocks!(state, |clock| clock
            .uncertainty(state.program.now)
            .as_seconds()),
    )?;

    format_metric(
        w,
        "statime_root_delay",
        "Estimated root delay (maximum error due to path asymmetry) for the clock",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_clocks!(state, |clock| clock.root_delay.as_seconds()),
    )?;

    format_metric(
        w,
        "statime_ntp_stratum",
        "NTP Stratum of the daemon at this time",
        &MetricType::Gauge,
        None,
        Measurement::simple(state.global_ntp.stratum),
    )?;

    format_metric(
        w,
        "statime_source_links",
        "How many links the source currently has",
        &MetricType::Gauge,
        None,
        collect_spawners!(state, |spawner| spawner.driven_links.len()),
    )?;

    format_metric(
        w,
        "statime_source_desired_links",
        "How many links the source wants to have",
        &MetricType::Gauge,
        None,
        collect_spawners!(state, |spawner| spawner.desired_links),
    )?;

    format_metric(
        w,
        "statime_link_offset",
        "Offset measured on this link",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_links!(state, |link| link.offset.as_seconds()),
    )?;

    format_metric(
        w,
        "statime_link_delay",
        "Delay measured on this link",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_some_links!(state, |link| link.delay.map(Duration::as_seconds)),
    )?;

    format_metric(
        w,
        "statime_link_active",
        "Is the link actively contributing to synchronizing our clocks.",
        &MetricType::Gauge,
        None,
        collect_links!(state, |link| u8::from(link.active)),
    )?;

    format_metric(
        w,
        "statime_link_request_interval",
        "Interval between making requests on this link.",
        &MetricType::Gauge,
        Some(Unit::Seconds),
        collect_some_links!(state, |link| link
            .request_interval
            .map(|interval| interval.as_secs_f64())),
    )?;

    format_metric(
        w,
        "statime_ntp_server_received_packets_total",
        "Number of incoming packets",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, received_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_accepted_packets_total",
        "Number of packets accepted",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, accepted_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_denied_packets_total",
        "Number of denied packets",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, denied_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_ignored_packets_total",
        "Number of packets ignored",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, ignored_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_rate_limited_packets_total",
        "Number of rate limited packets",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, rate_limited_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_response_send_errors_total",
        "Number of packets where there was an error responding",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, response_send_errors),
    )?;

    format_metric(
        w,
        "statime_ntp_server_nts_received_packets_total",
        "Number of incoming NTS packets",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, nts_received_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_nts_accepted_packets_total",
        "Number of NTS packets accepted",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, nts_accepted_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_nts_denied_packets_total",
        "Number of denied NTS packets",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, nts_denied_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_nts_rate_limited_packets_total",
        "Number of rate limited NTS packets",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, nts_rate_limited_packets),
    )?;

    format_metric(
        w,
        "statime_ntp_server_nts_nak_packets_total",
        "Number of NTS nak responses to packets",
        &MetricType::Counter,
        None,
        collect_ntp_servers!(state, nts_nak_packets),
    )?;

    format_metric(
        w,
        "statime_ntske_server_requests",
        "Number of NTS ke requests received by the NTSKE server.",
        &MetricType::Counter,
        None,
        collect_ntske_servers!(state, requests),
    )?;

    format_metric(
        w,
        "statime_ntske_server_success",
        "Number of NTS ke requests successfully handled by the NTSKE server.",
        &MetricType::Counter,
        None,
        collect_ntske_servers!(state, success),
    )?;

    format_metric(
        w,
        "statime_ntske_server_incompatible",
        "Number of NTS ke requests that turned out to be incompatible with the NTSKE server.",
        &MetricType::Counter,
        None,
        collect_ntske_servers!(state, incompatible),
    )?;

    format_metric(
        w,
        "statime_ntske_server_errors",
        "Number of NTS ke requests that ended with some sort of error trying to handle it.",
        &MetricType::Counter,
        None,
        collect_ntske_servers!(state, error),
    )?;

    format_metric(
        w,
        "statime_ntske_server_timeouts",
        "Number of NTS ke requests that timed out trying to handle them.",
        &MetricType::Counter,
        None,
        collect_ntske_servers!(state, timeout),
    )?;

    w.write_str("# EOF\n")?;
    Ok(())
}
