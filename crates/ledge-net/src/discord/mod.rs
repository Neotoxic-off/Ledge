//! Discord voice controls over the local RPC pipe, <https://docs.discord.com/developers/topics/rpc>.
//!
//! Works with the user's own Discord application only. The token of the Discord client is never read.

mod client;
mod connection;
mod event;
mod frame;
mod id;
mod oauth;
#[cfg(test)]
mod tests;
mod voice;

pub use client::Discord;
pub use event::Event;
pub use id::{ChannelId, ClientId, DeviceId, UserId};
pub use oauth::{AuthorizationCode, DISCORD_URL, OAuth, REDIRECT_URI, Tokens};
pub use voice::{Device, DeviceList, Microphone, Sound, VoiceChannel, VoiceSettings};
