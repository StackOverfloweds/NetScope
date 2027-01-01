#![allow(unsafe_code)]

use std::{ptr, slice};

use netscope_domain::network::{ProbeWarning, WifiInfo};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, ERROR_SERVICE_NOT_ACTIVE, HANDLE},
        NetworkManagement::WiFi::{
            WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces,
            WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, wlan_intf_opcode_current_connection,
        },
    },
    core::GUID,
};

const CLIENT_VERSION: u32 = 2;

struct Client(HANDLE);

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: the handle came from WlanOpenHandle and is closed once.
        unsafe { WlanCloseHandle(self.0, ptr::null()) };
    }
}

/// Current connection per adapter GUID, written the way `netdev` names adapters.
pub fn read() -> Result<Vec<(String, WifiInfo)>, ProbeWarning> {
    let mut handle = HANDLE::default();
    let mut version = 0;
    // SAFETY: both out pointers are valid.
    match unsafe { WlanOpenHandle(CLIENT_VERSION, ptr::null(), &mut version, &mut handle) } {
        0 => {}
        ERROR_SERVICE_NOT_ACTIVE => return Ok(vec![]),
        code => return Err(warning(code)),
    }
    let client = Client(handle);

    let mut list: *mut WLAN_INTERFACE_INFO_LIST = ptr::null_mut();
    // SAFETY: the handle is open and `list` is a valid out pointer.
    let code = unsafe { WlanEnumInterfaces(client.0, ptr::null(), &mut list) };
    if code != 0 {
        return Err(warning(code));
    }
    // SAFETY: on success the list holds `dwNumberOfItems` entries and is freed once, after copying.
    let adapters: Vec<GUID> = unsafe {
        let items = slice::from_raw_parts(
            ptr::addr_of!((*list).InterfaceInfo)
                .cast::<windows_sys::Win32::NetworkManagement::WiFi::WLAN_INTERFACE_INFO>(),
            (*list).dwNumberOfItems as usize,
        );
        let adapters = items.iter().map(|item| item.InterfaceGuid).collect();
        WlanFreeMemory(list.cast());
        adapters
    };

    let mut connections = vec![];
    for guid in adapters {
        match connection(&client, &guid) {
            Ok(info) => connections.push((format_guid(&guid), info)),
            Err(ERROR_ACCESS_DENIED) => return Err(warning(ERROR_ACCESS_DENIED)),
            Err(_) => {} // not connected
        }
    }
    Ok(connections)
}

fn connection(client: &Client, guid: &GUID) -> Result<WifiInfo, u32> {
    let mut size = 0;
    let mut data = ptr::null_mut();
    // SAFETY: the handle is open, and every pointer is valid for the call.
    let code = unsafe {
        WlanQueryInterface(
            client.0,
            guid,
            wlan_intf_opcode_current_connection,
            ptr::null(),
            &mut size,
            &mut data,
            ptr::null_mut(),
        )
    };
    if code != 0 {
        return Err(code);
    }
    // SAFETY: for this opcode Windows returns a WLAN_CONNECTION_ATTRIBUTES, freed once after copying.
    let association = unsafe {
        let association = (*data.cast::<WLAN_CONNECTION_ATTRIBUTES>()).wlanAssociationAttributes;
        WlanFreeMemory(data.cast());
        association
    };
    let length = (association.dot11Ssid.uSSIDLength as usize).min(association.dot11Ssid.ucSSID.len());
    let ssid = &association.dot11Ssid.ucSSID[..length];
    Ok(WifiInfo {
        ssid: (!ssid.is_empty()).then(|| String::from_utf8_lossy(ssid).into_owned()),
        bssid: Some(association.dot11Bssid.map(|byte| format!("{byte:02x}")).join(":")),
        signal_percent: u8::try_from(association.wlanSignalQuality).ok(),
        frequency_mhz: None,
    })
}

fn warning(code: u32) -> ProbeWarning {
    if code == ERROR_ACCESS_DENIED {
        return ProbeWarning {
            message: "Windows did not allow NetScope to read the WiFi name and signal".into(),
            remediation: Some(
                "Turn on location access for desktop apps in Settings > Privacy & security > Location."
                    .into(),
            ),
        };
    }
    ProbeWarning {
        message: format!("WiFi details could not be read (Windows error {code})"),
        remediation: None,
    }
}

fn format_guid(guid: &GUID) -> String {
    let d = guid.data4;
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        guid.data1, guid.data2, guid.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
    )
}
