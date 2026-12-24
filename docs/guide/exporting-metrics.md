# Exporting metrics

Statime supports exporting key operational metrics to an external [prometheus](https://prometheus.io/) instance.

## Installed from package

If Statime was installed from the packages distributed by us, the default configuration will already have enabled the observation socket. Furthermore, these packages contain a systemd unit file that enables the metrics exporter with a reasonable configuration. This can be enabled with
```sh
sudo systemctl enable --now statime-metrics
```

After enabling the metrics exporter, a prometheus metrics dataset will be served on `127.0.0.1:9975/metrics` by default. This can be adjusted with the following configuration section in [statime.toml](../man/statime.toml.5.md#observability) to expose this to Prometheus:

```toml
[observability]
metrics-exporter-listen = "[::]:9975"
```

Be sure to firewall this port so that only Prometheus instances have access.

## Metrics

The dataset will look something like:
```
# HELP statime_uptime_seconds Time that the daemon is running.
# TYPE statime_uptime_seconds gauge
# UNIT statime_uptime_seconds seconds
statime_uptime_seconds{version="2.0.0-beta.20261222",build_commit="5e8af860b3705087ce49df12707820649f14e653",build_commit_date="2026-12-22"} 13619.789600306
# HELP statime_accumulated_steps_seconds Accumulated amount of seconds that this clock has jumped.
# TYPE statime_accumulated_steps_seconds gauge
# UNIT statime_accumulated_steps_seconds seconds
statime_accumulated_steps_seconds{clock="system"} 0
# HELP statime_accumulated_steps_threshold_seconds Threshold for the accumulated amount of seconds this clock has to jump before the daemon aborts.
# TYPE statime_accumulated_steps_threshold_seconds gauge
# UNIT statime_accumulated_steps_threshold_seconds seconds
statime_accumulated_steps_threshold_seconds{clock="system"} -1
# HELP statime_offset_seconds Estimated offset of the current clock.
# TYPE statime_offset_seconds gauge
# UNIT statime_offset_seconds seconds
statime_offset_seconds{clock="system"} 0.000014604008860500588
# HELP statime_precision_seconds Estimated precision of the current clock.
# TYPE statime_precision_seconds gauge
# UNIT statime_precision_seconds seconds
statime_precision_seconds{clock="system"} 0.0000000009999999999615351
# HELP statime_accuracy_seconds Estimated accuracy of the current clock.
# TYPE statime_accuracy_seconds gauge
# UNIT statime_accuracy_seconds seconds
statime_accuracy_seconds{clock="system"} 0.00018226136384866682
# HELP statime_root_delay_seconds Estimated root delay (maximum error due to path asymmetry) for the clock.
# TYPE statime_root_delay_seconds gauge
# UNIT statime_root_delay_seconds seconds
statime_root_delay_seconds{clock="system"} 0.004308293496988311
# HELP statime_ntp_stratum NTP Stratum of the daemon at this time.
# TYPE statime_ntp_stratum gauge
statime_ntp_stratum 3
# HELP statime_source_links How many links the source currently has.
# TYPE statime_source_links gauge
statime_source_links{type="NTP pool",name="ntp.time.nl:123",id="2"} 2
statime_source_links{type="NTP pool",name="ntpd-rs.pool.ntp.org:123",id="1"} 4
# HELP statime_source_desired_links How many links the source wants to have.
# TYPE statime_source_desired_links gauge
statime_source_desired_links{type="NTP pool",name="ntp.time.nl:123",id="2"} 2
statime_source_desired_links{type="NTP pool",name="ntpd-rs.pool.ntp.org:123",id="1"} 4
# HELP statime_link_offset_seconds Offset measured on this link.
# TYPE statime_link_offset_seconds gauge
# UNIT statime_link_offset_seconds seconds
statime_link_offset_seconds{name="ntp.time.nl:123",id="0",source_id="2",network_address="94.198.159.10:123"} -0.0014019167746834845
statime_link_offset_seconds{name="ntp.time.nl:123",id="1",source_id="2",network_address="94.198.159.14:123"} -0.0005629167621395166
statime_link_offset_seconds{name="ntpd-rs.pool.ntp.org:123",id="5",source_id="1",network_address="82.67.41.119:123"} -0.00017756832197825208
statime_link_offset_seconds{name="ntpd-rs.pool.ntp.org:123",id="2",source_id="1",network_address="37.60.226.187:123"} -0.0000027312621317010684
statime_link_offset_seconds{name="ntpd-rs.pool.ntp.org:123",id="3",source_id="1",network_address="82.64.141.144:123"} 0.0002601608630175816
statime_link_offset_seconds{name="ntpd-rs.pool.ntp.org:123",id="4",source_id="1",network_address="51.91.67.70:123"} -0.003486485838838635
# HELP statime_link_delay_seconds Delay measured on this link.
# TYPE statime_link_delay_seconds gauge
# UNIT statime_link_delay_seconds seconds
statime_link_delay_seconds 0.008814023120453525
statime_link_delay_seconds 0.007082014073176451
statime_link_delay_seconds 0.0016593789557089453
statime_link_delay_seconds 0.004649293765604217
statime_link_delay_seconds 0.007321433471466159
statime_link_delay_seconds 0.0026944937298337
# HELP statime_link_active Is the link actively contributing to synchronizing our clocks..
# TYPE statime_link_active gauge
statime_link_active{name="ntp.time.nl:123",id="0",source_id="2",network_address="94.198.159.10:123"} 1
statime_link_active{name="ntp.time.nl:123",id="1",source_id="2",network_address="94.198.159.14:123"} 1
statime_link_active{name="ntpd-rs.pool.ntp.org:123",id="5",source_id="1",network_address="82.67.41.119:123"} 1
statime_link_active{name="ntpd-rs.pool.ntp.org:123",id="2",source_id="1",network_address="37.60.226.187:123"} 1
statime_link_active{name="ntpd-rs.pool.ntp.org:123",id="3",source_id="1",network_address="82.64.141.144:123"} 1
statime_link_active{name="ntpd-rs.pool.ntp.org:123",id="4",source_id="1",network_address="51.91.67.70:123"} 0
# HELP statime_link_request_interval_seconds Interval between making requests on this link..
# TYPE statime_link_request_interval_seconds gauge
# UNIT statime_link_request_interval_seconds seconds
statime_link_request_interval_seconds 4164.358320921
statime_link_request_interval_seconds 4143.449119927
statime_link_request_interval_seconds 4286.115624779
statime_link_request_interval_seconds 4249.804682627
statime_link_request_interval_seconds 4235.039239441
statime_link_request_interval_seconds 65.505661509
# HELP statime_ntp_server_received_packets_total Number of incoming packets.
# TYPE statime_ntp_server_received_packets_total counter
# HELP statime_ntp_server_accepted_packets_total Number of packets accepted.
# TYPE statime_ntp_server_accepted_packets_total counter
# HELP statime_ntp_server_denied_packets_total Number of denied packets.
# TYPE statime_ntp_server_denied_packets_total counter
# HELP statime_ntp_server_ignored_packets_total Number of packets ignored.
# TYPE statime_ntp_server_ignored_packets_total counter
# HELP statime_ntp_server_rate_limited_packets_total Number of rate limited packets.
# TYPE statime_ntp_server_rate_limited_packets_total counter
# HELP statime_ntp_server_response_send_errors_total Number of packets where there was an error responding.
# TYPE statime_ntp_server_response_send_errors_total counter
# HELP statime_ntp_server_nts_received_packets_total Number of incoming NTS packets.
# TYPE statime_ntp_server_nts_received_packets_total counter
# HELP statime_ntp_server_nts_accepted_packets_total Number of NTS packets accepted.
# TYPE statime_ntp_server_nts_accepted_packets_total counter
# HELP statime_ntp_server_nts_denied_packets_total Number of denied NTS packets.
# TYPE statime_ntp_server_nts_denied_packets_total counter
# HELP statime_ntp_server_nts_rate_limited_packets_total Number of rate limited NTS packets.
# TYPE statime_ntp_server_nts_rate_limited_packets_total counter
# HELP statime_ntp_server_nts_nak_packets_total Number of NTS nak responses to packets.
# TYPE statime_ntp_server_nts_nak_packets_total counter
# HELP statime_ntske_server_requests Number of NTS ke requests received by the NTSKE server..
# TYPE statime_ntske_server_requests counter
# HELP statime_ntske_server_success Number of NTS ke requests successfully handled by the NTSKE server..
# TYPE statime_ntske_server_success counter
# HELP statime_ntske_server_incompatible Number of NTS ke requests that turned out to be incompatible with the NTSKE server..
# TYPE statime_ntske_server_incompatible counter
# HELP statime_ntske_server_errors Number of NTS ke requests that ended with some sort of error trying to handle it..
# TYPE statime_ntske_server_errors counter
# HELP statime_ntske_server_timeouts Number of NTS ke requests that timed out trying to handle them..
# TYPE statime_ntske_server_timeouts counter
# EOF
```

## Installed through cargo or from source

When installed through cargo or from source, two things need to be configured manually: 

- Enable the observability socket in the Statime configuration.
- Configure the system to run statime-metrics as a service.

The observability socket can be enabled by adding the following to the configuration:
```toml
[observability]
observation-path = "/var/run/statime/observe"
```

Next, configure your system to run the statime-metrics binary as a service. For systemd based systems, an example is provided below.
```ini
[Unit]
Description=Time Synchronization Daemon (Statime) metrics exporter
Documentation=https://github.com/trifectatechfoundation/statime

[Service]
Type=notify
Restart=always
ExecStart=/usr/bin/statime-metrics
Environment="RUST_LOG=info"
User=statime-observe
Group=statime-observe

[Install]
WantedBy=multi-user.target
```
