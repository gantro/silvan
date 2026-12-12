//! X11 and Wayland desktop color preferences from the read-only XDG Settings portal.

use silvan_core::ColorScheme;
use std::{collections::HashMap, thread::JoinHandle, time::Duration};
use zbus::{
    blocking::{Connection, Proxy, connection::Builder},
    zvariant::OwnedValue,
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const COLOR_SCHEME: &str = "color-scheme";

pub(super) fn overlay_scrollbars() -> Option<bool> {
    interface_bool("overlay-scrolling")
}
pub(super) fn interface_bool(key: &str) -> Option<bool> {
    let connection = Builder::session()
        .ok()?
        .method_timeout(Duration::from_millis(200))
        .build()
        .ok()?;
    let settings = Proxy::new(&connection, PORTAL, PATH, SETTINGS).ok()?;
    let values: HashMap<String, HashMap<String, OwnedValue>> = settings
        .call("ReadAll", &(vec!["org.gnome.desktop.interface"],))
        .ok()?;
    bool::try_from(values.get("org.gnome.desktop.interface")?.get(key)?).ok()
}

fn scheme(value: &OwnedValue) -> Option<ColorScheme> {
    match u32::try_from(value).ok()? {
        1 => Some(ColorScheme::Dark),
        2 => Some(ColorScheme::Light),
        _ => None,
    }
}

pub(super) struct Preference {
    connection: Connection,
    worker: Option<JoinHandle<()>>,
}
impl Preference {
    pub fn subscribe(
        notify: impl Fn(Option<ColorScheme>) -> bool + Send + 'static,
    ) -> zbus::Result<(Option<ColorScheme>, Self)> {
        let connection = Builder::session()?
            .method_timeout(Duration::from_secs(1))
            .build()?;
        Self::on_connection(connection, notify)
    }
    fn on_connection(
        connection: Connection,
        notify: impl Fn(Option<ColorScheme>) -> bool + Send + 'static,
    ) -> zbus::Result<(Option<ColorScheme>, Self)> {
        let settings = Proxy::new(&connection, PORTAL, PATH, SETTINGS)?;
        // Subscribe before the snapshot so a preference change during startup is delivered.
        let changes = settings
            .receive_signal_with_args("SettingChanged", &[(0, APPEARANCE), (1, COLOR_SCHEME)])?;
        // ReadAll is available in both versions of the Settings interface.
        let values: HashMap<String, HashMap<String, OwnedValue>> =
            settings.call("ReadAll", &(vec![APPEARANCE],))?;
        let initial = values
            .get(APPEARANCE)
            .and_then(|v| v.get(COLOR_SCHEME))
            .and_then(scheme);
        let worker = std::thread::spawn(move || {
            for message in changes {
                if let Ok((_, _, value)) =
                    message.body().deserialize::<(String, String, OwnedValue)>()
                    && !notify(scheme(&value))
                {
                    break;
                }
            }
        });
        Ok((
            initial,
            Self {
                connection,
                worker: Some(worker),
            },
        ))
    }
}
impl Drop for Preference {
    fn drop(&mut self) {
        let _ = self.connection.clone().close();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
        sync::mpsc,
    };

    struct Settings;
    #[zbus::interface(name = "org.freedesktop.portal.Settings")]
    impl Settings {
        fn read_all(
            &self,
            namespaces: Vec<String>,
        ) -> HashMap<String, HashMap<String, OwnedValue>> {
            assert_eq!(namespaces, [APPEARANCE]);
            HashMap::from([(
                APPEARANCE.to_owned(),
                HashMap::from([(COLOR_SCHEME.to_owned(), 1u32.into())]),
            )])
        }
    }
    struct Bus(Child);
    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    #[test]
    #[ignore = "requires dbus-daemon to start a private test bus"]
    fn reads_initial_preference_and_receives_desktop_changes()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut bus = Bus(Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()?);
        let mut address = String::new();
        BufReader::new(bus.0.stdout.take().unwrap()).read_line(&mut address)?;
        let address = address.trim();
        let service = Builder::address(address)?
            .name(PORTAL)?
            .serve_at(PATH, Settings)?
            .build()?;
        let (tx, rx) = mpsc::channel();
        let (initial, watch) =
            Preference::on_connection(Builder::address(address)?.build()?, move |v| {
                tx.send(v).is_ok()
            })?;
        assert_eq!(initial, Some(ColorScheme::Dark));
        for (code, expected) in [
            (2u32, Some(ColorScheme::Light)),
            (0, None),
            (1, Some(ColorScheme::Dark)),
        ] {
            service.emit_signal(
                None::<&str>,
                PATH,
                SETTINGS,
                "SettingChanged",
                &(APPEARANCE, COLOR_SCHEME, OwnedValue::from(code)),
            )?;
            assert_eq!(rx.recv_timeout(Duration::from_secs(2))?, expected);
        }
        drop(watch);
        Ok(())
    }
}
