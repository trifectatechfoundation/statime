<!-- ---
title: STATIME(8) Statime 2.0.0-alpha.20261204 | Statime
--- -->

# NAME

`statime` - statime daemon and command line management interface

# SYNOPSIS

`statime` run [`-c` *path*] [`-l` *level*] [`-x`] \
`statime` validate [`-c` *path*] \
`statime` status [`-f` *format*] [`-c` *path*] \
`statime` list [`-c` *path*] \
`statime` force-sync [`-c` *path*] \
`statime` `-h` \
`statime` `-v`

# DESCRIPTION

The `statime` command runs the daemon and provides a command-line
interface for inspecting it and validating its configuration.

# OPTIONS

`-c` *path*, `--config`=*path*
:   Path to the configuration file. Commands that connect to the daemon read
    its socket addresses from this file. This defaults to
    `/etc/statime/statime.toml`.

`-f` *format*, `--format`=*format*
:   The output format for the status command. If not specified this defaults to
    *plain*. Alternatively the format *prometheus* is available to display the
    output in an OpenMetrics/Prometheus compatible format.

`-l` *level*, `--log-level`=*level*
:   Override the configured log level for the run command.

`-x`, `--no-clock-steering`
:   Disable system clock steering for the run command.

`-h`, `--help`
:   Display usage instructions.

`-v`, `--version`
:   Display version information.

# COMMANDS

`run`
:   Runs the Statime daemon.

`validate`
:   Checks if the configuration specified (or `/etc/statime/statime.toml` by
    default) is valid.

`status`
:   Returns status information about the current state of the statime daemon that
    the client connects to.

`list`
:   Lists sources and links reported by the running daemon.

`force-sync`
:   Interactively run a single synchronization of your clock. This command can
    be used to do a one-off synchronization to the time sources configured in
    your configuration file. This command should never be used without any
    validation by a human operator.

# RESERVED COMMANDS

`source` (`sources`) and `link` (`links`) appear in CLI help, but their
management operations are not yet implemented.

# SEE ALSO

[statime-metrics(8)](statime-metrics.8.md),
[statime.toml(5)](statime.toml.5.md)
