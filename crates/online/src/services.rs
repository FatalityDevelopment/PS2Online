//! What leads a console to the servers: the names they are found by and the
//! ports they are on.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr},
};

/// Servers a console finds by name, and where each port leads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Services {
    /// Names DNS answers itself, as `(suffix, address)`: a suffix matches
    /// the name and every name under it (`dnas.playstation.org` matches
    /// `gate1.us.dnas.playstation.org`). The first match wins.
    pub names: Vec<(String, Ipv4Addr)>,
    /// TCP ports and the host addresses they lead to.
    pub tcp: HashMap<u16, SocketAddr>,
    /// UDP ports and the host addresses they lead to.
    pub udp: HashMap<u16, SocketAddr>,
}

impl Services {
    /// The address `name` is answered with, if a rule covers it.
    pub fn resolve(&self, name: &str) -> Option<Ipv4Addr> {
        let name = name.trim_end_matches('.').to_ascii_lowercase();
        self.names.iter().find_map(|(suffix, address)| {
            let suffix = suffix.trim_start_matches("*.").trim_end_matches('.').to_ascii_lowercase();
            let matches = name == suffix
                || name.strip_suffix(&suffix).is_some_and(|head| head.ends_with('.'));
            matches.then_some(*address)
        })
    }
}
