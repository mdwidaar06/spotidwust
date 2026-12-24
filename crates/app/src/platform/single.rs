//! One Spotidwid at a time. The first instance listens on a loopback port;
//! a second launch finds it, asks it to show its window and exits.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::Duration;

const PORT: u16 = 8897;
const HELLO: &[u8] = b"spotidwid:show\n";

/// Returns false when another instance is running (and has been told to show).
pub fn claim() -> bool {
    let here = (Ipv4Addr::LOCALHOST, PORT);
    let mut bound = TcpListener::bind(here);
    if std::env::var_os(spotidwid_core::update::AFTER).is_some() {
        // The version before this one is on its way out.
        for _ in 0..100 {
            if bound.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            bound = TcpListener::bind(here);
        }
    }
    match bound {
        Ok(listener) => {
            std::thread::Builder::new()
                .name("single-instance".into())
                .spawn(move || {
                    for mut stream in listener.incoming().flatten() {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                        let mut buf = [0u8; 32];
                        if let Ok(n) = stream.read(&mut buf) {
                            if buf[..n].starts_with(b"spotidwid:show") {
                                super::send(super::Ext::Show);
                            }
                        }
                    }
                })
                .ok();
            true
        }
        Err(_) => match TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, PORT).into(), Duration::from_millis(500)) {
            Ok(mut stream) => {
                let _ = stream.write_all(HELLO);
                false
            }
            // Something else holds the port: run anyway rather than refuse to start.
            Err(_) => true,
        },
    }
}
