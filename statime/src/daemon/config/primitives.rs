use std::{
    array,
    fmt::{self, Display},
    marker::PhantomData,
    net::{AddrParseError, IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    num::ParseIntError,
    str::FromStr,
};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, Visitor},
};
use statime_algo::JumpThreshold;
use statime_base::{Duration, PollInterval};
use statime_config::{
    ConfigurableAtomic, ConfigurableDuration, InfiniteOr, IsNonNegative, IsPositive, NonNegative,
    Positive,
};

#[derive(Debug, Clone, PartialEq, Eq, ConfigurableAtomic)]
pub(crate) struct NetworkAddress {
    pub(crate) server: String,
    pub(crate) port: Option<u16>,
}

#[derive(Debug)]
pub(crate) enum NetworkAddressParseError {
    InvalidPort(ParseIntError),
    InvalidSocketAddr(AddrParseError),
}

impl std::fmt::Display for NetworkAddressParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetworkAddressParseError::InvalidPort(p) => write!(f, "Invalid port: {}", p),
            NetworkAddressParseError::InvalidSocketAddr(s) => {
                write!(f, "Invalid socket address: {}", s)
            }
        }
    }
}

impl std::error::Error for NetworkAddressParseError {}

impl Serialize for NetworkAddress {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self.port {
            Some(port) if self.server.contains(':') => {
                serializer.serialize_str(&format!("[{}]:{}", self.server, port))
            }
            Some(port) => serializer.serialize_str(&format!("{}:{}", self.server, port)),
            None => serializer.serialize_str(&self.server),
        }
    }
}

impl<'de> Deserialize<'de> for NetworkAddress {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        let raw_address = String::deserialize(deserializer)?;

        raw_address
            .parse::<NetworkAddress>()
            .map_err(serde::de::Error::custom)
    }
}

impl FromStr for NetworkAddress {
    type Err = NetworkAddressParseError;

    fn from_str(raw_address: &str) -> Result<Self, Self::Err> {
        if raw_address.split(':').count() > 2 {
            // Ipv6, parse it
            match raw_address.parse::<SocketAddr>() {
                Ok(socket_addr) => Ok(NetworkAddress {
                    server: socket_addr.ip().to_string(),
                    port: Some(socket_addr.port()),
                }),
                Err(e) => {
                    // Could be because of no port, add one and see
                    let address_with_port = format!("[{raw_address}]:1");
                    if let Ok(socket_addr) = address_with_port.parse::<SocketAddr>() {
                        Ok(NetworkAddress {
                            server: socket_addr.ip().to_string(),
                            port: None,
                        })
                    } else {
                        Err(NetworkAddressParseError::InvalidSocketAddr(e))
                    }
                }
            }
        } else if let Some((server_name, port)) = raw_address.split_once(':') {
            Ok(NetworkAddress {
                server: server_name.into(),
                port: Some(
                    port.parse()
                        .map_err(NetworkAddressParseError::InvalidPort)?,
                ),
            })
        } else {
            Ok(NetworkAddress {
                server: raw_address.into(),
                port: None,
            })
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ConfigurableAtomic)]
pub(crate) struct IpSubnet {
    pub(crate) addr: IpAddr,
    pub(crate) mask: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubnetParseError {
    Subnet,
    Ip(AddrParseError),
    Mask,
    MaskV4Range,
}

impl std::error::Error for SubnetParseError {}

impl Display for SubnetParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Subnet => write!(f, "Invalid subnet syntax"),
            Self::Ip(e) => write!(f, "{e} in subnet"),
            Self::Mask => write!(f, "Invalid subnet mask"),
            Self::MaskV4Range => write!(
                f,
                "Subnet mask overflows the IPv4 range of an IPv4-mapped IPv6 address"
            ),
        }
    }
}

impl From<AddrParseError> for SubnetParseError {
    fn from(value: AddrParseError) -> Self {
        Self::Ip(value)
    }
}

impl std::str::FromStr for IpSubnet {
    type Err = SubnetParseError;

    /// Parse a CIDR string (e.g. 192.168.1.0/24) and parse it as a subnet.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (addr, mask) = s.split_once('/').ok_or(SubnetParseError::Subnet)?;
        let addr: IpAddr = addr.parse()?;
        let mask: u8 = mask.parse().map_err(|_| SubnetParseError::Mask)?;

        let max_mask = match addr {
            IpAddr::V4(_) => Ipv4Addr::BITS,
            IpAddr::V6(_) => Ipv6Addr::BITS,
        };
        if u32::from(mask) > max_mask {
            return Err(SubnetParseError::Mask);
        }

        let min_mask = match addr {
            IpAddr::V4(ipv4_addr) => max_mask - ipv4_addr.to_bits().trailing_zeros(),
            IpAddr::V6(ipv6_addr) => max_mask - ipv6_addr.to_bits().trailing_zeros(),
        };
        if u32::from(mask) < min_mask {
            return Err(SubnetParseError::Mask);
        }

        // Canonicalize IPv4-mapped IPv6 addresses (e.g. `::ffff:192.168.0.0`)
        // to their IPv4 form so they match against canonicalized filtered IPs.
        let (addr, mask) = match (addr, addr.to_canonical()) {
            (IpAddr::V6(_), canonical @ IpAddr::V4(_)) => {
                // FIXME: make this a checked conversion once const_convert is stabilized long
                // enough (https://github.com/rust-lang/rust/issues/143773)
                const BITMASK_DIFF: u8 = (Ipv6Addr::BITS - Ipv4Addr::BITS) as u8;
                let mask = mask
                    .checked_sub(BITMASK_DIFF)
                    .ok_or(SubnetParseError::MaskV4Range)?;
                (canonical, mask)
            }
            _ => (addr, mask),
        };

        Ok(IpSubnet { addr, mask })
    }
}

impl Display for IpSubnet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.addr, self.mask)
    }
}

impl<'de> Deserialize<'de> for IpSubnet {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        std::str::FromStr::from_str(&s).map_err(de::Error::custom)
    }
}

impl Serialize for IpSubnet {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl From<IpSubnet> for statime_ntp::IpSubnet {
    fn from(value: IpSubnet) -> Self {
        Self {
            addr: value.addr,
            mask: value.mask,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, ConfigurableAtomic)]
#[serde(untagged)]
pub(crate) enum PotentiallyAsymetricThreshold {
    Symmetric(InfiniteOr<NonNegative<ConfigurableDuration>>),
    Asymmetric {
        forward: InfiniteOr<NonNegative<ConfigurableDuration>>,
        backward: InfiniteOr<NonNegative<ConfigurableDuration>>,
    },
}

impl From<PotentiallyAsymetricThreshold> for JumpThreshold {
    fn from(value: PotentiallyAsymetricThreshold) -> Self {
        match value {
            PotentiallyAsymetricThreshold::Symmetric(bound) => {
                let bound = match bound {
                    InfiniteOr::Infinite => None,
                    InfiniteOr::Finite(duration) => {
                        Some(statime_base::Duration::from(duration.into_inner()))
                    }
                };

                JumpThreshold {
                    backwards: bound,
                    forwards: bound,
                }
            }
            PotentiallyAsymetricThreshold::Asymmetric { forward, backward } => JumpThreshold {
                backwards: match backward {
                    InfiniteOr::Infinite => None,
                    InfiniteOr::Finite(duration) => {
                        Some(statime_base::Duration::from(duration.into_inner()))
                    }
                },
                forwards: match forward {
                    InfiniteOr::Infinite => None,
                    InfiniteOr::Finite(duration) => {
                        Some(statime_base::Duration::from(duration.into_inner()))
                    }
                },
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConfigurableAtomic)]
pub(crate) enum NtpVersion {
    V3,
    V4,
    V5,
}

impl<'de> Deserialize<'de> for NtpVersion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let version = u8::deserialize(deserializer)?;
        match version {
            3 => Ok(Self::V3),
            4 => Ok(Self::V4),
            5 => Ok(Self::V5),
            _ => Err(de::Error::custom(format!(
                "Invalid ntp version {}",
                version
            ))),
        }
    }
}

impl Serialize for NtpVersion {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u8(match self {
            NtpVersion::V3 => 3,
            NtpVersion::V4 => 4,
            NtpVersion::V5 => 5,
        })
    }
}

impl From<NtpVersion> for statime_ntp::NtpVersion {
    fn from(value: NtpVersion) -> Self {
        match value {
            NtpVersion::V3 => Self::V3,
            NtpVersion::V4 => Self::V4,
            NtpVersion::V5 => Self::V5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConfigurableAtomic)]
pub(crate) enum NtsNtpVersion {
    V4,
    V5,
}

impl<'de> Deserialize<'de> for NtsNtpVersion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let version = u8::deserialize(deserializer)?;
        match version {
            4 => Ok(Self::V4),
            5 => Ok(Self::V5),
            _ => Err(de::Error::custom(format!(
                "Invalid ntp version for nts {}",
                version
            ))),
        }
    }
}

impl Serialize for NtsNtpVersion {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u8(match self {
            Self::V4 => 4,
            Self::V5 => 5,
        })
    }
}

impl From<NtsNtpVersion> for statime_ntp::NtpVersion {
    fn from(value: NtsNtpVersion) -> Self {
        match value {
            NtsNtpVersion::V4 => Self::V4,
            NtsNtpVersion::V5 => Self::V5,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq, Copy, Clone, ConfigurableAtomic)]
pub struct ReferenceId {
    bytes: [u8; 4],
}

impl ReferenceId {
    pub(crate) const NONE: Self = ReferenceId { bytes: *b"XNON" };
}

impl From<ReferenceId> for statime_ntp::ReferenceId {
    fn from(value: ReferenceId) -> Self {
        Self::from_bytes(value.bytes)
    }
}

impl<'de> Deserialize<'de> for ReferenceId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ReferenceIdConfigVisitor;

        impl Visitor<'_> for ReferenceIdConfigVisitor {
            type Value = ReferenceId;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("up to 4-character ascii-string")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                let mut chars: Vec<char> = v.chars().collect();
                if chars.len() > 4 {
                    return Err(E::invalid_length(chars.len(), &self));
                }

                if chars.iter().any(|c| !c.is_ascii()) {
                    return Err(E::invalid_value(de::Unexpected::Str(v), &"ascii-string"));
                }

                Ok(ReferenceId {
                    bytes: array::from_fn(|i| {
                        chars
                            .get(i)
                            .and_then(|v| u8::try_from(*v).ok())
                            .unwrap_or(0)
                    }),
                })
            }
        }

        deserializer.deserialize_str(ReferenceIdConfigVisitor)
    }
}

impl Serialize for ReferenceId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut output = String::new();
        for c in self.bytes {
            if c == 0 {
                break;
            }
            output.push(c.into());
        }

        serializer.serialize_str(&output)
    }
}
