use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Explorer's taskbar window was not found")]
    TaskbarNotFound,
    #[error("Explorer refused to reserve space for the bar")]
    ReservationRefused,
    #[error("the image size does not match its pixels")]
    ImageSize,
    #[error("Windows call failed: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("cannot access the restore journal {path}: {source}")]
    Journal {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the restore journal {path} is not valid: {source}")]
    JournalFormat {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("another program keeps the clipboard open: {0}")]
    ClipboardBusy(windows::core::Error),
    #[error("the stored secret is not text")]
    SecretNotText,
    #[error("Windows refused to bring the window to the front")]
    FocusRefused,
    #[error("the window refuses to change")]
    WindowRefused,
    #[error("another program already changed this window in the same way")]
    WindowTaken,
    #[error("the window does not respond")]
    WindowNotResponding,
    #[error("Ledge does not open {0:?}")]
    TargetRefused(String),
    #[error("{0} takes no arguments: Windows would pass them to a shell")]
    ScriptArguments(PathBuf),
    #[error("{0} belongs to Windows: Ledge does not end it")]
    PartOfWindows(PathBuf),
    #[error("there is no icon for this window or file")]
    NoIcon,
    #[error("the picture is too large")]
    PictureTooLarge,
    #[error("cannot open the pipe: {0}")]
    Pipe(#[from] std::io::Error),
    #[error("the pointer image does not have the size it announces")]
    PointerImage,
    #[error("cannot write the file of an animated pointer")]
    PointerFile(#[source] std::io::Error),
    #[error("the process {0} plays no sound")]
    NoAudioSession(u32),
    #[error("Windows gives no access to the notifications")]
    NotificationAccess,
    #[error("no program is playing media")]
    NoMediaSession,
    #[error("this version of Windows does not let Ledge choose the sound device: {0}")]
    DeviceChoiceUnsupported(windows::core::Error),
    #[error("Windows keeps showing its own banners")]
    BannersRefused,
    #[error("this version of Windows keeps the night light in a way that Ledge does not know")]
    NightLightUnknown,
    #[error("this version of Windows does not let programs choose the power mode")]
    PowerCallMissing,
    #[error("Windows uses a power mode that Ledge does not know")]
    PowerModeUnknown,
    #[error("Windows does not let Ledge switch the radios")]
    RadioAccess,
    #[error("Windows does not let Ledge see the Wi-Fi networks")]
    WifiAccess,
    #[error("this PC has no such radio")]
    NoRadio,
    #[error("the main screen does not let programs change its brightness")]
    BrightnessUnsupported,
    #[error("Windows refused the right to turn off the PC")]
    ShutdownRefused,
    #[error("the DLL {0} has no menu hook")]
    HookMissing(PathBuf),
    #[error("no folder is shown in this window")]
    NoFolderView,
    #[error("{0} selected files are too many for this menu")]
    SelectionTooLarge(usize),
    #[error("Windows cannot show this window as a moving picture")]
    NoWindowPicture,
    #[error("this version of Windows does not let Ledge move windows between desktops")]
    DesktopsUnsupported,
    #[error("the drive is no longer there, or cannot be taken away")]
    DriveGone,
    #[error("Windows refused a request about a device: code {0}")]
    DeviceRefused(u32),
    #[error("Windows does not count the work of the graphics card: {0:#x}")]
    GraphicsCounter(u32),
    #[error("the {0} thread stopped before it was ready")]
    ThreadStopped(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
