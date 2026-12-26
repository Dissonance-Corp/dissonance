//! Finding the TVs on the network: mDNS/DNS-SD browse for `_googlecast._tcp`.
//!
//! Runs on its own thread while there is a call (the menu fills by itself,
//! like the system picker on the web and Android) and stops a little after
//! the call ends, so nothing goes on the network outside a call.
//!
//! Each Chromecast announces itself with TXT records: `id` (stable), `fn`
//! (the name its owner gave it), `md` (model) and `ca` (capabilities). Only
//! devices that can show video are listed: speakers and speaker groups are
//! left out.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};

use super::Device;
use crate::Store;

const SERVICE: &str = "_googlecast._tcp.local.";
/// `ca` bit 0: the device has a video output.
const CA_VIDEO_OUT: u32 = 1;
/// How long discovery outlives the call (a rejoin does not restart it).
const LINGER: Duration = Duration::from_secs(10);

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Starts browsing, unless it is already running.
pub fn ensure_running(store: Arc<Store>) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name("cast-discovery".into()).spawn(move || {
        if let Err(e) = browse(&store) {
            tracing::warn!("cast discovery stopped: {e}");
        }
        store.set_cast_devices(Vec::new());
        RUNNING.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

fn browse(store: &Store) -> Result<(), mdns_sd::Error> {
    let daemon = ServiceDaemon::new()?;
    let events = daemon.browse(SERVICE)?;
    let mut found: HashMap<String, Device> = HashMap::new();
    let mut no_call_since: Option<Instant> = None;
    loop {
        match events.recv_timeout(Duration::from_secs(1)) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let addrs = info.get_addresses().iter().map(|ip| ip.to_ip_addr()).collect();
                let device = device_from(
                    info.get_property_val_str("id"),
                    info.get_property_val_str("fn"),
                    info.get_property_val_str("md"),
                    info.get_property_val_str("ca"),
                    addrs,
                    info.get_port(),
                );
                let changed = match device {
                    Some(d) => found.insert(info.get_fullname().to_string(), d.clone()) != Some(d),
                    None => found.remove(info.get_fullname()).is_some(),
                };
                if changed {
                    publish(store, &found);
                }
            }
            Ok(ServiceEvent::ServiceRemoved(_, fullname)) => {
                if found.remove(&fullname).is_some() {
                    publish(store, &found);
                }
            }
            Ok(_) => {}
            Err(mdns_sd::RecvTimeoutError::Timeout) => {}
            Err(mdns_sd::RecvTimeoutError::Disconnected) => break,
        }
        if store.voice_session().is_some() {
            no_call_since = None;
        } else if no_call_since.get_or_insert_with(Instant::now).elapsed() > LINGER {
            break;
        }
    }
    let _ = daemon.shutdown();
    Ok(())
}

/// The TVs that answer within `wait` (for diagnostics: `examples/cast_probe.rs`).
pub fn scan(wait: Duration) -> Result<Vec<Device>, mdns_sd::Error> {
    let daemon = ServiceDaemon::new()?;
    let events = daemon.browse(SERVICE)?;
    let until = Instant::now() + wait;
    let mut found: HashMap<String, Device> = HashMap::new();
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match events.recv_timeout(left) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let addrs = info.get_addresses().iter().map(|ip| ip.to_ip_addr()).collect();
                let device = device_from(
                    info.get_property_val_str("id"),
                    info.get_property_val_str("fn"),
                    info.get_property_val_str("md"),
                    info.get_property_val_str("ca"),
                    addrs,
                    info.get_port(),
                );
                if let Some(d) = device {
                    found.insert(info.get_fullname().to_string(), d);
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = daemon.shutdown();
    Ok(unique_by_name(&found))
}

fn publish(store: &Store, found: &HashMap<String, Device>) {
    store.set_cast_devices(unique_by_name(found));
}

fn unique_by_name(found: &HashMap<String, Device>) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::with_capacity(found.len());
    for d in found.values() {
        // The same TV on two interfaces (Wi-Fi and cable) is listed once.
        if !devices.iter().any(|x| x.id == d.id) {
            devices.push(d.clone());
        }
    }
    devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    devices
}

/// A TV from its mDNS record, or `None` when it is not one (no video out, a
/// speaker group) or the record is incomplete.
pub(crate) fn device_from(
    id: Option<&str>,
    name: Option<&str>,
    model: Option<&str>,
    capabilities: Option<&str>,
    addrs: Vec<IpAddr>,
    port: u16,
) -> Option<Device> {
    let id = id.map(str::trim).filter(|s| !s.is_empty())?;
    if model.is_some_and(|m| m.eq_ignore_ascii_case("Google Cast Group")) {
        return None;
    }
    // A device that says what it can do and has no screen is a speaker.
    if let Some(ca) = capabilities.and_then(|c| c.trim().parse::<u32>().ok()) {
        if ca & CA_VIDEO_OUT == 0 {
            return None;
        }
    }
    // IPv4 first: link-local IPv6 needs a scope the socket may not have.
    let ip = addrs.iter().find(|ip| ip.is_ipv4()).or_else(|| addrs.first()).copied()?;
    if port == 0 {
        return None;
    }
    let model = model.map(str::trim).unwrap_or_default().to_string();
    let name = name.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| model.clone());
    Some(Device { id: id.to_string(), name, model, addr: SocketAddr::new(ip, port) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn a_tv_is_listed_with_its_name_and_address() {
        let d = device_from(Some("abc"), Some("Sala de estar"), Some("Chromecast"), Some("201221"), vec![v4("192.168.0.20")], 8009).unwrap();
        assert_eq!(d.id, "abc");
        assert_eq!(d.name, "Sala de estar");
        assert_eq!(d.addr, "192.168.0.20:8009".parse().unwrap());
    }

    #[test]
    fn speakers_and_groups_are_left_out() {
        // A Nest speaker: no video out bit.
        assert!(device_from(Some("s"), Some("Cozinha"), Some("Google Nest Mini"), Some("199172"), vec![v4("10.0.0.2")], 8009).is_none());
        assert!(device_from(Some("g"), Some("Casa toda"), Some("Google Cast Group"), Some("4101"), vec![v4("10.0.0.3")], 32187).is_none());
    }

    #[test]
    fn an_unknown_capability_list_does_not_hide_a_device() {
        assert!(device_from(Some("x"), Some("TV"), Some("Smart TV"), None, vec![v4("10.0.0.4")], 8009).is_some());
        assert!(device_from(Some("x"), Some("TV"), Some("Smart TV"), Some("junk"), vec![v4("10.0.0.4")], 8009).is_some());
    }

    #[test]
    fn prefers_ipv4_and_names_by_model_when_unnamed() {
        let addrs = vec!["fe80::1".parse().unwrap(), v4("10.0.0.5")];
        let d = device_from(Some("y"), Some("  "), Some("Chromecast Ultra"), Some("5"), addrs, 8009).unwrap();
        assert_eq!(d.addr.ip(), v4("10.0.0.5"));
        assert_eq!(d.name, "Chromecast Ultra");
    }

    #[test]
    fn incomplete_records_are_skipped() {
        assert!(device_from(None, Some("TV"), None, Some("5"), vec![v4("10.0.0.6")], 8009).is_none());
        assert!(device_from(Some("z"), Some("TV"), None, Some("5"), vec![], 8009).is_none());
        assert!(device_from(Some("z"), Some("TV"), None, Some("5"), vec![v4("10.0.0.6")], 0).is_none());
    }
}
