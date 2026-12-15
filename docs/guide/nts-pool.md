# NTS pool experiments

Network Time Security (NTS) is an extension to the NTP protocol aimed at
securing the communication between NTP clients and servers. A pool for servers
supporting NTS has recently been set up at <https://sectime.org/>

## Using the SRV variant of the pool

Statime supports using the SRV variant of the sectime pool. It can be used by
adding the following source in the configuration:
```toml
[[source]]
type = "ntp-pool"
nts = true
enable-srv-resolution = true
address = "srv.sectime.org"
```

Note that SRV pool support is still experimental and usage of it may trigger bugs.

## Participating in the NTS pool

Statime versions newer than 1.7.0-alpha.20251003 (still called ntpd-rs at that 
time) support being added to this pool. This guide will assume you are running 
statime version 2.0.0 or later, and have already setup an NTS server using the 
instructions in [our NTS guide](./nts.md).

### Adding your server

To add an NTS server to the pool, on the pool website add the domain name of
the server on the `Time sources` page after logging in. The pool will give you
an authentication key the pool will use to authenticate itself to your NTS
server. This key will need to be added to the Statime configuration to allow
the pool to handle NTS key exchange connections for your server.

To add this key, modify the Statime configuration at `/etc/statime/statime.toml`,
adding to the `[[server]]` section of your nts-ke server the following:
```toml
accepted-pool-authentication-tokens = ["<YOUR TOKEN HERE>"]
```

After restarting your server, it will start accepting requests from the pool,
and you will start to see your score on the pool website increase. When this
happens, your server is succesfully configured for use in the pool.
