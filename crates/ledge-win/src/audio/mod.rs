//! Volumes, devices, the sound visualiser and the sounds of Windows.

mod cue;
mod device;
mod policy;
mod session;
mod spectrum;
mod visualiser;
mod volume;
mod watch;

pub use cue::{Cue, play_cue, stop_cue};
pub use device::{AudioDevice, AudioDeviceId, DeviceRole, Direction, devices};
pub use policy::set_default_device;
pub use session::{
    AudioSession, SessionOwner, change_process_volume, sessions, set_process_mute,
    set_process_volume,
};
pub use spectrum::{BAND_COUNT, Bands};
pub use visualiser::Visualiser;
pub use volume::{Level, Mute, Volume, master, set_master_mute, set_master_volume};
pub use watch::{AudioChange, AudioWatcher};
