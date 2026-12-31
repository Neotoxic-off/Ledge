//! The link between a switch and the part of Windows that it connects to.

use ledge_core::switch::Switch;
use ledge_win::Result;

#[derive(Default)]
pub enum Listening<T> {
    #[default]
    Off,
    /// Windows refused. It is not asked again until the user turns the switch off and on.
    Refused,
    On(T),
}

impl<T> Listening<T> {
    /// Connects or disconnects when the switch has moved.
    pub fn follow(&mut self, switch: Switch, connect: impl FnOnce() -> Result<T>) {
        match (switch, &*self) {
            (Switch::Off, _) => *self = Self::Off,
            (Switch::On, Self::Off) => {
                *self = connect().map_or_else(
                    |error| {
                        eprintln!("ledge: this feature stays off: {error}");
                        Self::Refused
                    },
                    Self::On,
                );
            }
            (Switch::On, _) => {}
        }
    }

    pub const fn connected(&self) -> Option<&T> {
        match self {
            Self::On(link) => Some(link),
            Self::Off | Self::Refused => None,
        }
    }

    pub const fn connected_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::On(link) => Some(link),
            Self::Off | Self::Refused => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use ledge_win::Error;

    use super::*;

    #[test]
    fn a_refusal_is_not_repeated_until_the_switch_moves() {
        let mut listening: Listening<u8> = Listening::default();
        listening.follow(Switch::On, || Err(Error::TaskbarNotFound));
        listening.follow(Switch::On, || Ok(1));
        assert_eq!(listening.connected(), None);
        listening.follow(Switch::Off, || Ok(2));
        listening.follow(Switch::On, || Ok(3));
        listening.follow(Switch::On, || Ok(4));
        assert_eq!(listening.connected(), Some(&3));
    }
}
