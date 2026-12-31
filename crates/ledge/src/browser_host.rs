//! `ledge.exe` as the browsers start it: carries messages between their extension and the running Ledge.

use std::{io, thread};

use anyhow::Context;
use ledge_net::browser::{read_message, write_message};
use ledge_win::pipe::{self, FOREVER, PipeStream};

const ARGUMENT: &str = "--browser-host";
/// The id that Chrome and Edge give the extension, from the key in its manifest.
pub const CHROMIUM_ORIGIN: &str = "chrome-extension://ikeimndipibnlakehlglfpnimabdclem/";
pub const FIREFOX_ID: &str = "downloads@ledge.local";
/// Names the pipe between the two processes.
pub const PIPE: &str = "Downloads";

/// A browser cannot be told which arguments to use. Chrome and Edge give the origin of the
/// extension first; Firefox gives the path of the manifest, then the id of the extension.
pub fn is_asked_by(arguments: &[String]) -> bool {
    match arguments {
        [first, ..] if first == ARGUMENT || first == CHROMIUM_ORIGIN => true,
        [_, second, ..] => second == FIREFOX_ID,
        _ => false,
    }
}

/// Runs until the browser or Ledge closes. The messages are checked by the side that uses
/// them: Ledge, or the extension.
pub fn forward() -> anyhow::Result<()> {
    let Some(mut ledge) = PipeStream::open(&pipe::own_path(PIPE)?, FOREVER)? else {
        return Ok(());
    };
    let orders = ledge.try_clone()?;
    // It ends with the process.
    thread::Builder::new()
        .name("ledge orders".to_owned())
        .spawn(move || forward_orders(orders))?;
    let mut browser = io::stdin().lock();
    while let Some(message) = read_message(&mut browser).context("cannot read the browser")? {
        write_message(&mut ledge, &message).context("Ledge has closed")?;
    }
    Ok(())
}

fn forward_orders(mut ledge: PipeStream) {
    let mut browser = io::stdout().lock();
    let mut forward_one = || {
        let order = read_message(&mut ledge)?;
        order.map_or(Ok(false), |order| {
            write_message(&mut browser, &order).map(|()| true)
        })
    };
    loop {
        match forward_one() {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => return eprintln!("ledge: cannot forward an order: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsers_are_recognised_by_their_arguments() {
        let is_asked = |arguments: &[&str]| {
            let owned: Vec<String> = arguments.iter().map(ToString::to_string).collect();
            is_asked_by(&owned)
        };
        assert!(is_asked(&[ARGUMENT]));
        assert!(is_asked(&[CHROMIUM_ORIGIN, "--parent-window=0"]));
        assert!(is_asked(&[r"C:\host.json", FIREFOX_ID]));
        assert!(!is_asked(&[]));
        assert!(!is_asked(&["restore"]));
        assert!(!is_asked(&["chrome-extension://another/"]));
    }
}
