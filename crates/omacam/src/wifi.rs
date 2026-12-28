//! Joining the network a QR code names, through NetworkManager's D-Bus
//! interface: the password never appears on a command line or in the log.

use std::collections::HashMap;
use std::time::Duration;

use gtk::gio;
use gtk::glib::{self, prelude::*, variant::ObjectPath, Variant};
use gtk4 as gtk;

use omacam_core::qr::{Security, Wifi};

const NM: &str = "org.freedesktop.NetworkManager";
const WIFI_DEVICE: u32 = 2;
const ACTIVATED: u32 = 2;
const DEACTIVATED: u32 = 4;
/// Long enough for a slow router; a wrong password is known sooner.
const WAIT: Duration = Duration::from_secs(40);

type Section = HashMap<String, Variant>;

/// The connection as NetworkManager wants it.
pub fn connection(w: &Wifi) -> HashMap<String, Section> {
    let mut all: HashMap<String, Section> = HashMap::new();
    all.insert(
        "connection".into(),
        HashMap::from([
            ("type".into(), "802-11-wireless".to_variant()),
            ("id".into(), w.ssid.to_variant()),
        ]),
    );
    all.insert(
        "802-11-wireless".into(),
        HashMap::from([
            ("ssid".into(), w.ssid.as_bytes().to_variant()),
            ("mode".into(), "infrastructure".to_variant()),
            ("hidden".into(), w.hidden.to_variant()),
        ]),
    );
    let security: &[(&str, &str)] = match w.security {
        Security::Open => return all,
        Security::Wep => &[("key-mgmt", "none"), ("wep-key0", &w.password)],
        Security::Wpa => &[("key-mgmt", "wpa-psk"), ("psk", &w.password)],
        Security::Sae => &[("key-mgmt", "sae"), ("psk", &w.password)],
    };
    all.insert(
        "802-11-wireless-security".into(),
        security
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_variant()))
            .collect(),
    );
    all
}

async fn call(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Result<Variant, glib::Error> {
    bus.call_future(
        Some(NM),
        path,
        interface,
        method,
        args,
        None,
        gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
        30_000,
    )
    .await
}

async fn property(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    name: &str,
) -> Result<Variant, glib::Error> {
    let args = (interface, name).to_variant();
    let reply = call(
        bus,
        path,
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(&args),
    )
    .await?;
    let inner = reply.child_value(0);
    Ok(inner.as_variant().unwrap_or(inner))
}

/// Join, and wait until it worked. A network that can't be joined is not
/// kept. The error is for people.
pub async fn join(w: &Wifi) -> Result<(), String> {
    let plain = |e: glib::Error| {
        // The message only: it names no setting's value.
        tracing::warn!(error = %e.message(), "NetworkManager");
        "NetworkManager didn't accept it".to_string()
    };
    let bus = gio::bus_get_future(gio::BusType::System)
        .await
        .map_err(plain)?;
    let root = "/org/freedesktop/NetworkManager";
    let devices = property(&bus, root, NM, "AllDevices")
        .await
        .map_err(plain)?;
    let mut wifi = None;
    for d in devices.iter().filter_map(|v| v.get::<ObjectPath>()) {
        let kind = property(&bus, d.as_str(), &format!("{NM}.Device"), "DeviceType").await;
        if kind.ok().and_then(|v| v.get::<u32>()) == Some(WIFI_DEVICE) {
            wifi = Some(d);
            break;
        }
    }
    let Some(device) = wifi else {
        return Err("This phone's Wi-Fi isn't available".into());
    };
    let any = ObjectPath::try_from("/").expect("a path");
    let args = (connection(w), device, any).to_variant();
    let reply = call(&bus, root, NM, "AddAndActivateConnection", Some(&args))
        .await
        .map_err(plain)?;
    let (Some(profile), Some(active)) = (
        reply.child_value(0).get::<ObjectPath>(),
        reply.child_value(1).get::<ObjectPath>(),
    ) else {
        return Err("NetworkManager gave no answer".into());
    };
    let interface = format!("{NM}.Connection.Active");
    let since = std::time::Instant::now();
    while since.elapsed() < WAIT {
        glib::timeout_future(Duration::from_millis(400)).await;
        let state = property(&bus, active.as_str(), &interface, "State").await;
        // The object is gone once a join has failed.
        match state.ok().and_then(|v| v.get::<u32>()) {
            Some(ACTIVATED) => return Ok(()),
            None | Some(DEACTIVATED) => break,
            Some(_) => {}
        }
    }
    let settings = format!("{NM}.Settings.Connection");
    if let Err(e) = call(&bus, profile.as_str(), &settings, "Delete", None).await {
        tracing::warn!(error = %e.message(), "the failed network stays saved");
    }
    Err("Couldn't join: wrong password, or out of range".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_as_network_manager_wants_them() {
        let mut w = Wifi {
            ssid: "Caf\u{e9}".into(),
            password: "secret123".into(),
            security: Security::Wpa,
            hidden: true,
        };
        let c = connection(&w);
        let v = (c.clone(),).to_variant();
        assert_eq!(v.type_().as_str(), "(a{sa{sv}})");
        let ssid = &c["802-11-wireless"]["ssid"];
        assert_eq!(ssid.type_().as_str(), "ay");
        assert_eq!(ssid.get::<Vec<u8>>().unwrap(), "Caf\u{e9}".as_bytes());
        assert_eq!(
            c["802-11-wireless-security"]["psk"]
                .get::<String>()
                .unwrap(),
            "secret123"
        );
        w.security = Security::Open;
        assert!(!connection(&w).contains_key("802-11-wireless-security"));
    }
}
