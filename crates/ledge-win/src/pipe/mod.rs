//! Named pipes: Ledge listens on one of its own, and talks on those of other programs.

mod server;
mod stream;
mod user;

use std::path::PathBuf;

pub use server::PipeServer;
pub use stream::{FOREVER, Interrupter, PipeStream};

use crate::Result;

/// The name of one of Ledge's pipes. Each Windows user has their own.
///
/// # Errors
/// Fails when Windows does not tell who the user is.
pub fn own_path(purpose: &str) -> Result<PathBuf> {
    let user = user::current_user()?;
    Ok(PathBuf::from(format!(r"\\.\pipe\Ledge.{purpose}.{user}")))
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        thread,
        time::Duration,
    };

    use super::*;
    use crate::Error;

    const LONG: Duration = Duration::from_secs(30);

    fn test_path(purpose: &str) -> Result<PathBuf> {
        own_path(&format!("Test.{purpose}.{}", std::process::id()))
    }

    #[test]
    fn the_server_reads_each_client_until_it_leaves() -> Result<()> {
        let path = test_path("Server")?;
        let mut server = PipeServer::open(&path)?;
        for message in ["first", "second"] {
            let target = path.clone();
            let client = thread::spawn(move || -> Result<()> {
                if let Some(mut pipe) = PipeStream::open(&target, LONG)? {
                    pipe.write_all(message.as_bytes())?;
                }
                Ok(())
            });
            let mut received = String::new();
            server.accept()?.read_to_string(&mut received)?;
            assert_eq!(received, message);
            assert!(client.join().is_ok_and(|sent| sent.is_ok()));
        }
        Ok(())
    }

    #[test]
    fn one_end_writes_while_it_reads() -> Result<()> {
        let path = test_path("Duplex")?;
        let mut server = PipeServer::open(&path)?;
        let client = thread::spawn(move || -> Result<()> {
            let mut order = [0; 5];
            if let Some(mut pipe) = PipeStream::open(&path, LONG)? {
                pipe.read_exact(&mut order)?;
                pipe.write_all(&order)?;
            }
            Ok(())
        });
        let mut reader = server.accept()?;
        let mut writer = reader.try_clone()?;
        let answer = thread::spawn(move || -> Result<String> {
            let mut received = String::new();
            reader.read_to_string(&mut received)?;
            Ok(received)
        });
        writer.write_all(b"pause")?;
        assert!(client.join().is_ok_and(|sent| sent.is_ok()));
        assert!(matches!(answer.join(), Ok(Ok(text)) if text == "pause"));
        Ok(())
    }

    #[test]
    fn a_name_already_taken_is_refused() -> Result<()> {
        let path = test_path("Taken")?;
        let _first = PipeServer::open(&path)?;
        assert!(matches!(PipeServer::open(&path), Err(Error::Windows(_))));
        Ok(())
    }

    #[test]
    fn a_missing_pipe_is_not_an_error() -> Result<()> {
        let path = test_path("Missing")?;
        assert!(PipeStream::open(&path, LONG)?.is_none());
        Ok(())
    }
}
