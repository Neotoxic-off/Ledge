//! The Wi-Fi networks in range. These calls wait: use them from a worker thread.
//!
//! Since Windows 11 24H2, the list and the scan need the location permission. The name of the
//! connected network does not.

use std::{ffi::c_void, ptr, slice};

use windows::{
    Networking::Connectivity::{ConnectionProfile, NetworkConnectivityLevel, NetworkInformation},
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, ERROR_SERVICE_NOT_ACTIVE, HANDLE, WIN32_ERROR},
        NetworkManagement::WiFi::{
            DOT11_BSS_TYPE, DOT11_SSID, WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
            WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST,
            WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO, WLAN_INTERFACE_INFO_LIST,
            WlanCloseHandle, WlanConnect, WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory,
            WlanGetAvailableNetworkList, WlanOpenHandle, WlanScan,
            wlan_connection_mode_discovery_unsecure, wlan_connection_mode_profile,
        },
    },
    core::{GUID, HSTRING, PCWSTR},
};

use crate::{
    Error, Result,
    interop::{ensure_com, text_until_zero},
};

/// The version of the interface since Windows Vista.
const CLIENT_VERSION: u32 = 2;

/// What this PC knows of a network, from the closest to the most distant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bond {
    Connected,
    /// Windows has its password.
    Saved,
    /// It needs a password that Windows does not have.
    Secured,
    Open,
}

/// The strength of a network, in bars from 1 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Signal {
    Weak,
    Fair,
    Good,
    Strong,
}

impl Signal {
    /// Windows gives a quality from 0 to 100.
    const fn from_quality(quality: u32) -> Self {
        match quality {
            0..25 => Self::Weak,
            25..50 => Self::Fair,
            50..75 => Self::Good,
            _ => Self::Strong,
        }
    }
}

/// What Windows needs to join a network.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkId {
    adapter: GUID,
    ssid: Vec<u8>,
    bss_type: i32,
    /// Empty when Windows has no profile for it.
    profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Chosen by its owner: clean it before showing it.
    pub name: String,
    pub signal: Signal,
    pub bond: Bond,
    pub id: NetworkId,
}

/// The name of the connected network. It needs no permission.
///
/// # Errors
/// Fails when Windows does not list its connections.
pub fn connected_name() -> Result<Option<String>> {
    ensure_com()?;
    let profiles = NetworkInformation::GetConnectionProfiles()?;
    Ok(profiles
        .into_iter()
        .filter_map(|profile| name_of(&profile).ok())
        .find(|name| !name.is_empty()))
}

/// Empty for a connection that is not a live Wi-Fi one.
fn name_of(profile: &ConnectionProfile) -> windows::core::Result<String> {
    let is_live = profile.IsWlanConnectionProfile()?
        && profile.GetNetworkConnectivityLevel()? != NetworkConnectivityLevel::None;
    if !is_live {
        return Ok(String::new());
    }
    let details = profile.WlanConnectionProfileDetails()?;
    Ok(details.GetConnectedSsid()?.to_string_lossy())
}

/// The networks in range, strongest first, each name once.
///
/// # Errors
/// Fails with [`Error::WifiAccess`] without the location permission, and with [`Error::NoRadio`]
/// on a PC without a Wi-Fi adapter.
pub fn networks() -> Result<Vec<Network>> {
    let client = Client::open()?;
    let mut found = Vec::new();
    let mut outcome = Ok(());
    for adapter in client.adapters()? {
        match client.networks(adapter) {
            Ok(mut list) => found.append(&mut list),
            Err(error) => outcome = Err(error),
        }
    }
    // An adapter that is off does not hide what another one sees.
    if found.is_empty() {
        outcome?;
    }
    Ok(merged(found))
}

/// Asks the adapters to look around. The list is complete a few seconds later.
///
/// # Errors
/// Fails like [`networks`].
pub fn scan() -> Result<()> {
    let client = Client::open()?;
    for adapter in client.adapters()? {
        // SAFETY: the handle is open and the identifier outlives the call.
        check(unsafe { WlanScan(client.0, &raw const adapter, None, None, None) })?;
    }
    Ok(())
}

/// Starts to join a saved or an open network. Windows finishes later.
///
/// # Errors
/// Fails when Windows refuses the network.
pub fn connect(network: &NetworkId) -> Result<()> {
    let client = Client::open()?;
    let profile = HSTRING::from(&network.profile);
    let mut ssid = network.ssid();
    let mut wanted = WLAN_CONNECTION_PARAMETERS {
        dot11BssType: DOT11_BSS_TYPE(network.bss_type),
        ..Default::default()
    };
    if profile.is_empty() {
        wanted.wlanConnectionMode = wlan_connection_mode_discovery_unsecure;
        wanted.pDot11Ssid = &raw mut ssid;
    } else {
        wanted.wlanConnectionMode = wlan_connection_mode_profile;
        wanted.strProfile = PCWSTR(profile.as_ptr());
    }
    // SAFETY: the handle is open, and the parameters, the profile and the SSID outlive the call.
    check(unsafe {
        WlanConnect(
            client.0,
            &raw const network.adapter,
            &raw const wanted,
            None,
        )
    })
}

/// Leaves the network of the adapter that `network` uses.
///
/// # Errors
/// Fails when the adapter is gone.
pub fn disconnect(network: &NetworkId) -> Result<()> {
    let client = Client::open()?;
    // SAFETY: the handle is open and the identifier outlives the call.
    check(unsafe { WlanDisconnect(client.0, &raw const network.adapter, None) })
}

impl NetworkId {
    fn ssid(&self) -> DOT11_SSID {
        let mut ssid = DOT11_SSID::default();
        for (place, byte) in ssid.ucSSID.iter_mut().zip(&self.ssid) {
            *place = *byte;
            ssid.uSSIDLength += 1;
        }
        ssid
    }
}

/// A session with the Wi-Fi service.
struct Client(HANDLE);

impl Client {
    fn open() -> Result<Self> {
        let mut version = 0;
        let mut handle = HANDLE::default();
        // SAFETY: both results are written to live variables.
        check(unsafe { WlanOpenHandle(CLIENT_VERSION, None, &raw mut version, &raw mut handle) })?;
        Ok(Self(handle))
    }

    fn adapters(&self) -> Result<Vec<GUID>> {
        let mut answer = WlanBuffer::<WLAN_INTERFACE_INFO_LIST>(ptr::null_mut());
        // SAFETY: the handle is open, and the guard frees the list.
        check(unsafe { WlanEnumInterfaces(self.0, None, &raw mut answer.0) })?;
        // SAFETY: the call succeeded, so the list exists until the guard is dropped.
        let count = unsafe { (*answer.0).dwNumberOfItems };
        // SAFETY: only the address of a field of the living list is taken.
        let first = unsafe { &raw const (*answer.0).InterfaceInfo };
        // SAFETY: Windows wrote `count` items one after the other from this field on.
        let items = unsafe { items(first.cast::<WLAN_INTERFACE_INFO>(), count) };
        if items.is_empty() {
            return Err(Error::NoRadio);
        }
        Ok(items.iter().map(|item| item.InterfaceGuid).collect())
    }

    fn networks(&self, adapter: GUID) -> Result<Vec<Network>> {
        let mut answer = WlanBuffer::<WLAN_AVAILABLE_NETWORK_LIST>(ptr::null_mut());
        // SAFETY: the handle is open, the identifier outlives the call, and the guard frees the list.
        check(unsafe {
            WlanGetAvailableNetworkList(self.0, &raw const adapter, 0, None, &raw mut answer.0)
        })?;
        // SAFETY: the call succeeded, so the list exists until the guard is dropped.
        let count = unsafe { (*answer.0).dwNumberOfItems };
        // SAFETY: only the address of a field of the living list is taken.
        let first = unsafe { &raw const (*answer.0).Network };
        // SAFETY: Windows wrote `count` items one after the other from this field on.
        let items = unsafe { items(first.cast::<WLAN_AVAILABLE_NETWORK>(), count) };
        Ok(items
            .iter()
            .filter_map(|item| described(adapter, item))
            .collect())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `open` and is not used afterwards.
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

/// A list that the Wi-Fi service allocated. It is null until a call fills it.
struct WlanBuffer<T>(*mut T);

impl<T> Drop for WlanBuffer<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the service allocated this memory for us and nothing uses it afterwards.
            unsafe { WlanFreeMemory(self.0.cast_const().cast::<c_void>()) };
        }
    }
}

/// # Safety
/// `count` items must follow each other from `first` on, and live as long as the result.
unsafe fn items<'list, T>(first: *const T, count: u32) -> &'list [T] {
    // SAFETY: the caller promises that the items exist.
    unsafe { slice::from_raw_parts(first, usize::try_from(count).unwrap_or(0)) }
}

fn check(status: u32) -> Result<()> {
    match WIN32_ERROR(status) {
        ERROR_ACCESS_DENIED => Err(Error::WifiAccess),
        // The service does not run on a PC without an adapter.
        ERROR_SERVICE_NOT_ACTIVE => Err(Error::NoRadio),
        other => Ok(other.ok()?),
    }
}

/// `None` for a network that hides its name.
fn described(adapter: GUID, item: &WLAN_AVAILABLE_NETWORK) -> Option<Network> {
    let length = usize::try_from(item.dot11Ssid.uSSIDLength).ok()?;
    let ssid = item.dot11Ssid.ucSSID.get(..length)?;
    if ssid.is_empty() {
        return None;
    }
    Some(Network {
        name: String::from_utf8_lossy(ssid).into_owned(),
        signal: Signal::from_quality(item.wlanSignalQuality),
        bond: bond(item.dwFlags, item.bSecurityEnabled.as_bool()),
        id: NetworkId {
            adapter,
            ssid: ssid.to_vec(),
            bss_type: item.dot11BssType.0,
            profile: text_until_zero(&item.strProfileName),
        },
    })
}

const fn bond(flags: u32, is_secured: bool) -> Bond {
    if flags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0 {
        Bond::Connected
    } else if flags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0 {
        Bond::Saved
    } else if is_secured {
        Bond::Secured
    } else {
        Bond::Open
    }
}

/// Windows lists a network once per profile, per kind of security and per adapter. The closest
/// bond wins, so that an open network never takes the place of a secured one with its name.
fn merged(mut found: Vec<Network>) -> Vec<Network> {
    found.sort_by_key(|network| network.bond);
    let mut unique: Vec<Network> = Vec::new();
    for network in found {
        match unique.iter_mut().find(|known| known.name == network.name) {
            Some(known) => known.signal = known.signal.max(network.signal),
            None => unique.push(network),
        }
    }
    unique.sort_by(|one, other| {
        let closest = || (one.bond, &one.name).cmp(&(other.bond, &other.name));
        other.signal.cmp(&one.signal).then_with(closest)
    });
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(name: &str, signal: Signal, bond: Bond) -> Network {
        Network {
            name: name.to_owned(),
            signal,
            bond,
            id: NetworkId::default(),
        }
    }

    #[test]
    fn each_name_is_listed_once_and_the_strongest_comes_first() {
        let list = merged(vec![
            network("Harbour", Signal::Strong, Bond::Secured),
            network("Attic", Signal::Weak, Bond::Open),
            network("Harbour", Signal::Fair, Bond::Connected),
            network("Bakery", Signal::Strong, Bond::Saved),
        ]);
        let expected = [
            network("Harbour", Signal::Strong, Bond::Connected),
            network("Bakery", Signal::Strong, Bond::Saved),
            network("Attic", Signal::Weak, Bond::Open),
        ];
        assert_eq!(list, expected);
    }

    #[test]
    fn an_open_network_does_not_replace_a_secured_one_with_its_name() {
        let list = merged(vec![
            network("Harbour", Signal::Strong, Bond::Open),
            network("Harbour", Signal::Weak, Bond::Secured),
        ]);
        assert_eq!(list, [network("Harbour", Signal::Strong, Bond::Secured)]);
    }

    #[test]
    fn the_quality_becomes_one_to_four_bars() {
        let signals = [0, 24, 25, 74, 75, 100].map(Signal::from_quality);
        let expected = [
            Signal::Weak,
            Signal::Weak,
            Signal::Fair,
            Signal::Good,
            Signal::Strong,
            Signal::Strong,
        ];
        assert_eq!(signals, expected);
    }

    #[test]
    fn a_connection_is_closer_than_a_profile_and_a_profile_than_a_password() {
        let both = WLAN_AVAILABLE_NETWORK_CONNECTED | WLAN_AVAILABLE_NETWORK_HAS_PROFILE;
        assert_eq!(bond(both, true), Bond::Connected);
        assert_eq!(bond(WLAN_AVAILABLE_NETWORK_HAS_PROFILE, true), Bond::Saved);
        assert_eq!((bond(0, true), bond(0, false)), (Bond::Secured, Bond::Open));
    }

    #[test]
    fn a_hidden_network_is_left_out_and_a_name_keeps_its_bytes() {
        let mut item = WLAN_AVAILABLE_NETWORK::default();
        assert_eq!(described(GUID::default(), &item), None);
        item.dot11Ssid.ucSSID[..5].copy_from_slice(b"Attic");
        item.dot11Ssid.uSSIDLength = 5;
        let network = described(GUID::default(), &item);
        let shown = network.as_ref().map(|one| one.name.as_str());
        assert_eq!(shown, Some("Attic"));
        let ssid = network.map(|one| one.id.ssid());
        assert_eq!(ssid, Some(item.dot11Ssid));
    }

    /// Prints no name: they are private.
    #[test]
    #[ignore = "reads the networks of this PC"]
    fn the_networks_of_this_pc_are_readable() {
        let outcome = networks().map(|list| list.len());
        let is_connected = connected_name().map(|name| name.is_some());
        println!("networks: {outcome:?}, connected: {is_connected:?}");
        assert!(is_connected.is_ok());
        assert!(matches!(
            outcome,
            Ok(_) | Err(Error::NoRadio | Error::WifiAccess)
        ));
    }
}
