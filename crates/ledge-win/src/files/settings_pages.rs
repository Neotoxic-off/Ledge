//! The pages of Windows Settings that the search can open.

/// One page. Its address opens with `LaunchTarget::Link`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsPage {
    pub name: &'static str,
    pub address: &'static str,
}

const fn page(name: &'static str, address: &'static str) -> SettingsPage {
    SettingsPage { name, address }
}

pub const SETTINGS_PAGES: &[SettingsPage] = &[
    page("Settings", "ms-settings:"),
    page("About this PC", "ms-settings:about"),
    page("Accessibility", "ms-settings:easeofaccess"),
    page("Accounts", "ms-settings:yourinfo"),
    page("Activation", "ms-settings:activation"),
    page("Advanced display", "ms-settings:display-advanced"),
    page("Airplane mode", "ms-settings:network-airplanemode"),
    page("App volume and mixer", "ms-settings:apps-volume"),
    page("Apps for websites", "ms-settings:appsforwebsites"),
    page("Autoplay", "ms-settings:autoplay"),
    page("Backup", "ms-settings:backup"),
    page("Bluetooth", "ms-settings:bluetooth"),
    page("Camera", "ms-settings:camera"),
    page("Camera privacy", "ms-settings:privacy-webcam"),
    page("Captions", "ms-settings:easeofaccess-closedcaptioning"),
    page("Clipboard", "ms-settings:clipboard"),
    page("Colour filters", "ms-settings:easeofaccess-colorfilter"),
    page("Colours", "ms-settings:colors"),
    page("Contrast themes", "ms-settings:easeofaccess-highcontrast"),
    page("Date and time", "ms-settings:dateandtime"),
    page("Default apps", "ms-settings:defaultapps"),
    page("Delivery optimisation", "ms-settings:delivery-optimization"),
    page("Developer settings", "ms-settings:developers"),
    page("Diagnostics", "ms-settings:privacy-feedback"),
    page("Display", "ms-settings:display"),
    page("Do not disturb", "ms-settings:quiethours"),
    page("Email and accounts", "ms-settings:emailandaccounts"),
    page("Ethernet", "ms-settings:network-ethernet"),
    page("Find my device", "ms-settings:findmydevice"),
    page("Fonts", "ms-settings:fonts"),
    page("Game bar", "ms-settings:gaming-gamebar"),
    page("Game captures", "ms-settings:gaming-gamedvr"),
    page("Game mode", "ms-settings:gaming-gamemode"),
    page("Graphics", "ms-settings:display-advancedgraphics"),
    page("Installed apps", "ms-settings:appsfeatures"),
    page(
        "Keyboard accessibility",
        "ms-settings:easeofaccess-keyboard",
    ),
    page("Language and region", "ms-settings:regionlanguage"),
    page("Location privacy", "ms-settings:privacy-location"),
    page("Lock screen", "ms-settings:lockscreen"),
    page("Magnifier", "ms-settings:easeofaccess-magnifier"),
    page("Microphone privacy", "ms-settings:privacy-microphone"),
    page("Mobile hotspot", "ms-settings:network-mobilehotspot"),
    page("Mouse", "ms-settings:mousetouchpad"),
    page("Mouse pointer", "ms-settings:easeofaccess-mousepointer"),
    page("Multitasking", "ms-settings:multitasking"),
    page("Narrator", "ms-settings:easeofaccess-narrator"),
    page("Network and internet", "ms-settings:network-status"),
    page("Night light", "ms-settings:nightlight"),
    page("Notifications", "ms-settings:notifications"),
    page("Optional features", "ms-settings:optionalfeatures"),
    page("Personalisation", "ms-settings:personalization"),
    page("Phone link", "ms-settings:mobile-devices"),
    page("Power and sleep", "ms-settings:powersleep"),
    page("Printers and scanners", "ms-settings:printers"),
    page("Privacy", "ms-settings:privacy"),
    page("Projecting to this PC", "ms-settings:project"),
    page("Proxy", "ms-settings:network-proxy"),
    page("Recovery", "ms-settings:recovery"),
    page("Remote desktop", "ms-settings:remotedesktop"),
    page("Search permissions", "ms-settings:search-permissions"),
    page("Sign-in options", "ms-settings:signinoptions"),
    page("Sound", "ms-settings:sound"),
    page("Sound devices", "ms-settings:sound-devices"),
    page("Speech", "ms-settings:speech"),
    page("Start menu", "ms-settings:personalization-start"),
    page("Startup apps", "ms-settings:startupapps"),
    page("Storage", "ms-settings:storagesense"),
    page("Taskbar", "ms-settings:taskbar"),
    page("Text size", "ms-settings:easeofaccess-display"),
    page("Themes", "ms-settings:themes"),
    page("Touchpad", "ms-settings:devices-touchpad"),
    page("Troubleshoot", "ms-settings:troubleshoot"),
    page("Typing", "ms-settings:typing"),
    page("USB", "ms-settings:usb"),
    page("VPN", "ms-settings:network-vpn"),
    page("Wallpaper", "ms-settings:personalization-background"),
    page("Wi-Fi", "ms-settings:network-wifi"),
    page("Windows Security", "ms-settings:windowsdefender"),
    page("Windows Update", "ms-settings:windowsupdate"),
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn pages_have_distinct_names_and_settings_addresses() {
        let names: HashSet<&str> = SETTINGS_PAGES.iter().map(|page| page.name).collect();
        let addresses: HashSet<&str> = SETTINGS_PAGES.iter().map(|page| page.address).collect();
        assert_eq!(names.len(), SETTINGS_PAGES.len());
        assert_eq!(addresses.len(), SETTINGS_PAGES.len());
        assert!(
            addresses
                .iter()
                .all(|address| address.starts_with("ms-settings:"))
        );
    }
}
