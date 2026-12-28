// SPDX-License-Identifier: MIT
//! The session bus: the service's own name, and news from others. Alarms ring without it too; it
//! is looked for again until it is there.
use crate::daemon::{Inbox, Post};
use crate::{PATH, SERVICE};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::blocking::{connection, Connection, MessageIterator};
use zbus::object_server::SignalEmitter;

/// The connection while there is one.
#[derive(Clone, Default)]
pub struct Session(Arc<Mutex<Option<Connection>>>);

impl Session {
    pub fn get(&self) -> Option<Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn set(&self, connection: Option<Connection>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = connection;
    }
    pub fn changed(&self, state: &str) {
        if let Some(bus) = self.get() {
            let _ = bus.emit_signal(None::<&str>, PATH, SERVICE, "Changed", &(state,));
        }
    }
}

struct Service(Post);

#[zbus::interface(name = "org.omamobile.Alarm1")]
impl Service {
    /// JSON in, JSON out: docs/CONTRACT.md.
    fn request(&self, request: String) -> String {
        let (reply, answer) = sync_channel(1);
        self.0.send(Inbox::Request(request, reply));
        answer.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| crate::request::fail("internal", "The service did not answer.").json().to_string())
    }
    /// The whole state, whenever something in it has changed.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, state: String) -> zbus::Result<()>;
}

fn connect(post: &Post) -> zbus::Result<(Connection, MessageIterator)> {
    let bus = connection::Builder::session()?.method_timeout(Duration::from_secs(5)).serve_at(PATH, Service(post.clone()))?.build()?;
    let news = MessageIterator::from(&bus);
    let dbus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
    for member in ["ActionInvoked"] {
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.freedesktop.Notifications")?.member(member)?.build();
        dbus.add_match_rule(rule)?;
    }
    bus.request_name_with_flags(SERVICE, zbus::fdo::RequestNameFlags::DoNotQueue.into())?;
    Ok((bus, news))
}

/// Keeps the connection up, in a thread of its own.
pub fn run(session: Session, post: Post) {
    std::thread::spawn(move || {
        let mut told = false;
        loop {
            match connect(&post) {
                Ok((bus, news)) => {
                    told = false;
                    session.set(Some(bus));
                    post.send(Inbox::Bus);
                    for message in news {
                        let Ok(message) = message else { break };
                        let header = message.header();
                        let member = header.member().map(|m| m.as_str().to_string());
                        if header.interface().map(|i| i.as_str()) != Some("org.freedesktop.Notifications") {
                            continue;
                        }
                        if member.as_deref() == Some("ActionInvoked") {
                            if let Ok((id, action)) = message.body().deserialize::<(u32, String)>() {
                                post.send(Inbox::Action(id, action));
                            }
                        }
                    }
                    session.set(None);
                }
                Err(e) if !told => {
                    told = true;
                    eprintln!("omalarmd: no session bus, or the name is taken: {e}. Trying again.");
                }
                Err(_) => {}
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}
