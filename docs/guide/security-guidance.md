# Hardening Statime

A correct system clock is critical for both security and the proper functioning of software. For instance, determining the validity of a TLS certificate relies on the system time. Running and debugging a distributed system is much easier, and in some cases only feasible, when the machines are all synchronized. This guide provides some guidance on what to think about when hardening Statime for your setup.

## The Availability - Correctness tradeoff

When hardening Statime, one of the larger challenges is a fundamental tradeoff between:

- availability of synchronization: Statime should actively and continually synchronize with external sources
- risk of missteering: Statime should not blindly follow external sources: they may be compromised

Many of the measures against missteering increase the risk of unavailability and vice versa. You must decide what the correct balance is for your use case.

For instance, the risk of missteering is large if your system deals with public key cryptography. The security of the current web certificate system hinges on having a rough (<1day) consensus on what time it is. Similarly, the security and functioning of your applications may also be affected. A tradeoff that limits the risk of missteering is probably the correct choice.

On the other hand, a lack of synchronization can cause issues in a distributed system. Such systems require a small upper bound on the time difference between the machines they run on. When time synchronization fails the clocks can quickly drift outside of these bounds and the system may fail. Furthermore, it may be most important that the machines are synchronized with each other, not necessarily that they use the true time. Configuring Statime for maximum availability seems the best approach for this scenario.

Since there is no universally best solution to this tradeoff, you as the end user will have to consider which of these factors weighs more heavily, and adjust your configuration accordingly.

## Network Time Security
Anyone in the network path can send malicious NTP packets. You can configure compatible time sources to always use [Network Time Security (NTS)](./nts.md) if you want to prevent this kind of attack.

NTS does not protect against:

- an actor in the network path dropping packets with the aim to reduce availability or delaying packets with the intent to missteer.
- malicious remote servers that you trust and reach over NTS, but send incorrect measurements with the intent to missteer.

## Limiting incorrect steering

Statime can query multiple remote time servers for the current time. This allows it to detect and discard outliers that provide an incorrect time. The synchronization algorithm always requires a strict majority of the reachable servers (those that it is able to actively communicate with) to agree on the current time before making adjustments to the clock. Furthermore, to prevent an attacker to just reduce the available servers to only its own through denial of service attacks, the minimum number of agreeing servers can also be configured through `minimum-agreeing-sources`.

In its operation, Statime influences the clock in two ways:

* **frequency adjustment:** Statime can adjust the clock frequency to compensate for hardware inaccuracies and to slowly correct small offsets to the system clock. This process can change the clock by in the worst case at most $1000$ microseconds every second, meaning that any incorrect steering of frequency will need at least 1000 days to reach an offset of 1 day.
* **step adjustment** the second method of steering is jumping (stepping) the clock. This allows for compensation of larger errors, but also provides more opportunity to an attacker for introducing large errors to the system clock.

Frequency adjustments are essentially impossible to exploit by an attacker. The threat lies in big jump adjustments. To prevent incorrect jump adjustments, Statime allows the configuration of jump limits. When these limits are exceeded, the daemon assumes that an unrecoverable problem has occurred and aborts. That means no synchronization will occur and the system's time will drift.

The jump limits come in three variants:

- `single-jump-abort-threshold` sets limits on any individual jump during operations. Use of this can limit the maximum change to the clock induced in one operation.
- `startup-jump-abort-threshold` is applied instead of the `single-jump-abort-threshold` during the first clock correction after startup. Its main use is to allow systems with a poor or no real time clock to still properly synchronize their time on startup, even when a very strict `single-jump-abort-threshold` is in place.
- `accumulated-jump-abort-threshold` limits the maximum adjustment made through all clock jumps after startup combined over the time the daemon is running. It can be used to provide protection against circumvention of the single jump limit through repeated jumps just below the `single-jump-abort-threshold`.

What values to choose for these thresholds depends on what the expected maximum offset of the system clock will be during normal operations and startup.

Again, note that the thresholds are enforced through Statime aborting when they are exceeded. Hence, strict values for these will limit the daemons ability to automatically adjust to sudden changes to the clock, potentially decreasing availability of the time synchronization.

For each of these limits you can also configure a warning using `single-jump-warning-threshold`, `startup-jump-warning-threshold` and `accumulated-jump-warning-threshold`.

When aborting due to the above thresholds, a log message along the lines of the one below is shown:
```
2026-12-24T15:13:47.241584Z ERROR statime_algo: Total amount jumped on clock ClockId(0) too big: 1.0955429173966582h, aborting.
```

If the clock is significantly wrong, the force-sync command in [statime](../man/statime.8.md) can be used to manually correct the systemclock back to a reasonable starting point.

### The risks of rebooting Statime

Because the `startup-jump-abort-threshold` is typically higher than the `single-jump-abort-threshold`, rebooting Statime makes bigger jump adjustments possible. Furthermore, rebooting clears the total accumulated jump, and repeated reboots can allow an attacker to bypass the protections offered by `accumulated-jump-abort-threshold`.

For these reasons we recommend to not automatically restart Statime. Rather, an administrator should check on a stopped Statime process to determine whether a restart is benign at the current point in time or if it could worsen an ongoing attack. In the latter case, the attack must first be mitigated before allowing the Statime daemon to restart.

## Increasing availability

The best way to increase availability of time synchronization is to increase the number of servers Statime queries for the current time. When combined with a (relatively) small value for `minimum-agreeing-sources`, this will allow Statime to keep synchronizing the local time even if multiple upstream servers fail.

For servers being completely unavailable, this is the difference between the number of configured time sources and `minimum-agreeing-sources`. However, note that fewer than half the servers can fail with incorrect time information before impacting time synchronization.

The downside of a large number of upstream time servers is that an attacker aimed at missteering your local clock is provided with more avenues to do so, because they will need to compromise a smaller fraction of upstream servers to gain clock control. The attacker can then ensure synchronization with that subset through denial of service attacks on the other upstream servers.

If insufficient servers are available for synchronizing the time, the clock is not being synchronized.
This can happen at times, especially during bootup. If synchronization is lost after bootup, what you see depends on the cause.

### Unreachable sources
If sources become unreachable, they time out and are no longer marked as used.
This takes around 10 minutes with a poll interval of 64s.
The offset is set to +0.000ns, and the delay and age of last measurement are reset:

```
Sources:                                                        age of
                                                             last mea-     poll
used id    name                            offset      delay  surement interval
===============================================================================
     1     ntpd-rs.pool.ntp.org:123 (NTP pool 4/4)
     1/12  87.238.174.133:123            +0.000ns                         1.1m 
     1/13  82.192.71.220:123             +0.000ns                         1.1m 
     1/14  172.233.59.169:123            +0.000ns                         1.1m 
     1/15  209.250.249.159:123           +0.000ns                         1.1m 
-------------------------------------------------------------------------------
```

As a consequence, `statime status` will show an NTP stratum of `16`:

```
Synchronization status:
Offset:		+267.104us±7.318ms
Delay:		 8.543ms
NTP Stratum:	 16
```

### Disagreeing sources
If sources are reachable but disagree, they do not time out, and stay marked as used.
This scenario can be detected by their diverging offsets in `statime source list`:

```
Sources:                                                        age of
                                                             last mea-     poll
used id    name                            offset      delay  surement interval
===============================================================================
     1     fake-pool.example.com:123 (NTP pool 4/4)
 X   1/0   192.0.2.10:123                -0.913ms    9.569ms    18.0s     1.1m 
 X   1/1   192.0.2.20:123               +26.413h     7.844ms    18.9s     1.1m 
 X   1/2   192.0.2.30:123                +1.721ms    7.633ms    42.3s     1.1m 
 X   1/3   192.0.2.40:123               +26.413h     7.775ms    17.9s     1.1m 
-------------------------------------------------------------------------------
```

As a consequence the uncertainty in `statime status` will also drift to higher levels:

```
Synchronization status:
Offset:		+1.284ms±48.217ms
Delay:		 8.543ms
NTP Stratum:	 3
```

Note that the uncertainty only shows an estimate of how far the local clock has drifted.
As no measurements are being used, this uncertainty will slowly keep growing over time.
In this case ±48.217ms reflects roughly a day of clock drift.

## Configuration, logs and observability

There are more aspects of Statime besides clock steering that must be considered for secure operations.

The clock steering is based on the Statime configuration file. If an attacker can modify this configuration file, all protections configured in it are meaningless. We recommend that operating system facilities (e.g. permissions) be used to restrict who can edit the configuration and, depending on what threats are expected, who can read it.

Similarly, for logs it is recommended to restrict who can read the logs. It is also strongly advisable to configure log rotation and limits on the maximum size of the log through the systems logging facilities, to prevent logs from accidentally becoming so large as to impede normal system operation. When configured with a `log-level` of info or higher, the daemon should not log in direct response to random network traffic. However, log output is proportional to the number of remote time sources configured.

Furthermore, the Statime daemon can be configured to expose two sockets:

- The observe socket is read-only and exposes some of the source and clock
  algorithm state.
- The control socket accepts commands and allows changing of some of the
  configuration settings.

When enabled, these sockets are by default exposed with quite generous
permissions (`0o666` for observation and `0o660` for control). For a hardened setup, it may be desirable to further restrict access to these sockets, or to leave them disabled. The configuration allows stricter permissions for these sockets to be configured through the `observation-permissions` and `control-permissions` options.
