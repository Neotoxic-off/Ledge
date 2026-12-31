//! What the connection to the internet carried. The name of the network is private: it is never read here.

use std::net::Ipv4Addr;

use windows::Win32::{
    Foundation::WIN32_ERROR,
    NetworkManagement::IpHelper::{
        GetBestInterface, GetIfEntry2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IF_TYPE_PPP,
        IF_TYPE_PROP_VIRTUAL, IF_TYPE_TUNNEL, IF_TYPE_WWANPP, IF_TYPE_WWANPP2, MIB_IF_ROW2,
    },
};

use crate::Result;

/// Any address of the internet: Windows only looks for the way to it, and sends nothing.
// shortcut: a PC that has only IPv6 seems offline, use `GetBestInterfaceEx` when one shows up.
const FAR_AWAY: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);

/// How the PC is connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    WiFi,
    Ethernet,
    Mobile,
    Vpn,
    Other,
}

impl Link {
    const fn of(kind: u32) -> Self {
        match kind {
            IF_TYPE_IEEE80211 => Self::WiFi,
            IF_TYPE_ETHERNET_CSMACD => Self::Ethernet,
            IF_TYPE_WWANPP | IF_TYPE_WWANPP2 => Self::Mobile,
            IF_TYPE_PPP | IF_TYPE_PROP_VIRTUAL | IF_TYPE_TUNNEL => Self::Vpn,
            _ => Self::Other,
        }
    }
}

/// The bytes that an interface carried since it started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Carried {
    /// Changes with the connection.
    pub interface: u32,
    pub link: Link,
    pub received: u64,
    pub sent: u64,
}

/// Reads the one interface that leads to the internet, so that nothing is counted twice. `None` when
/// the PC is offline.
///
/// # Errors
/// Fails when Windows does not describe the interface.
pub fn carried() -> Result<Option<Carried>> {
    let mut interface = 0;
    // Windows expects the bytes of the address in their order in memory.
    let address = u32::from_ne_bytes(FAR_AWAY.octets());
    // SAFETY: the number outlives the call.
    let status = unsafe { GetBestInterface(address, &raw mut interface) };
    if status != 0 {
        return Ok(None);
    }
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: interface,
        ..MIB_IF_ROW2::default()
    };
    // SAFETY: the row names its interface and outlives the call.
    let outcome: WIN32_ERROR = unsafe { GetIfEntry2(&raw mut row) };
    outcome.ok()?;
    Ok(Some(Carried {
        interface,
        link: Link::of(row.Type),
        received: row.InOctets,
        sent: row.OutOctets,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_a_link_is_known() {
        assert_eq!(Link::of(IF_TYPE_IEEE80211), Link::WiFi);
        assert_eq!(Link::of(IF_TYPE_PROP_VIRTUAL), Link::Vpn);
        assert_eq!(Link::of(0), Link::Other);
    }

    #[test]
    fn what_was_carried_only_grows() -> Result<()> {
        // Nothing to compare on a PC that is offline.
        if let (Some(before), Some(after)) = (carried()?, carried()?) {
            assert_eq!(before.interface, after.interface);
            assert!(before.received <= after.received && before.sent <= after.sent);
        }
        Ok(())
    }
}
