//! Turns D-Bus signals from fprintd, UPower and logind into events.

use std::collections::HashMap;

use futures_util::StreamExt;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedFd, OwnedVariant, message::Type};

const FPRINT: &str = "net.reactivated.Fprint";
const FPRINT_DEVICE: &str = "net.reactivated.Fprint.Device";
const UPOWER: &str = "org.freedesktop.UPower";
const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const DBUS: &str = "org.freedesktop.DBus";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Debug, PartialEq)]
pub enum Event {
    FingerNeeded(bool),
    FingerprintResult { matched: bool },
    PowerChanged,
    Sleep,
    Wake,
}

pub struct Bus {
    connection: Connection,
    /// One stream for everything, so events keep their order.
    stream: MessageStream,
    /// Unique name behind each service, to ignore signals faked by others.
    owners: HashMap<&'static str, String>,
}

impl Bus {
    pub async fn connect() -> zbus::Result<Self> {
        let connection = Connection::system().await?;
        let stream = MessageStream::from(&connection);
        let dbus = zbus::fdo::DBusProxy::new(&connection).await?;
        let mut owners = HashMap::new();
        for (service, interface, member) in [
            (FPRINT, PROPERTIES, "PropertiesChanged"),
            (FPRINT, FPRINT_DEVICE, "VerifyStatus"),
            (UPOWER, PROPERTIES, "PropertiesChanged"),
            (LOGIND, LOGIND_MANAGER, "PrepareForSleep"),
        ] {
            let signal = || MatchRule::builder().msg_type(Type::Signal);
            let owner = signal().sender(DBUS).member("NameOwnerChanged");
            dbus.add_match_rule(owner.add_arg(service).build()?).await?;
            let event = signal().sender(service).interface(interface);
            dbus.add_match_rule(event.member(member).build()?).await?;
            // Fails if the service is not running, which is normal for fprintd.
            if let Ok(owner) = dbus.get_name_owner(service.try_into()?).await {
                owners.insert(service, owner.to_string());
            }
        }
        Ok(Self {
            connection,
            stream,
            owners,
        })
    }

    /// Waits for the next event. An error means the bus connection is gone.
    pub async fn next(&mut self) -> zbus::Result<Event> {
        loop {
            let message = self.stream.next().await.ok_or(zbus::Error::InputOutput(
                std::sync::Arc::new(std::io::ErrorKind::ConnectionAborted.into()),
            ))??;
            if let Some(event) = decode(&message, &mut self.owners) {
                return Ok(event);
            }
        }
    }

    /// Asks logind to wait for us before sleeping, until the result is dropped.
    pub async fn delay_sleep(&self) -> zbus::Result<OwnedFd> {
        let reply = self
            .connection
            .call_method(
                Some(LOGIND),
                "/org/freedesktop/login1",
                Some(LOGIND_MANAGER),
                "Inhibit",
                &(
                    "sleep",
                    "framework-glow",
                    "Hand LED back to firmware",
                    "delay",
                ),
            )
            .await?;
        reply.body().deserialize()
    }
}

fn decode(message: &Message, owners: &mut HashMap<&'static str, String>) -> Option<Event> {
    if message.message_type() != Type::Signal {
        return None;
    }
    let header = message.header();
    let sender = header.sender()?.as_str();
    let member = header.member()?.as_str();
    let body = message.body();

    if sender == DBUS {
        if member != "NameOwnerChanged" {
            return None;
        }
        let (name, _, new): (String, String, String) = body.deserialize().ok()?;
        let service = [FPRINT, UPOWER, LOGIND].into_iter().find(|s| *s == name)?;
        if new.is_empty() {
            owners.remove(service);
        } else {
            owners.insert(service, new);
        }
        // Stop waiting if fprintd goes away in the middle of a prompt.
        return (service == FPRINT).then_some(Event::FingerNeeded(false));
    }

    let service = owners.iter().find(|(_, owner)| *owner == sender)?.0;
    match (*service, header.interface()?.as_str(), member) {
        (FPRINT, PROPERTIES, "PropertiesChanged") => {
            let (_, changed, _): (String, HashMap<String, OwnedVariant>, Vec<String>) =
                body.deserialize().ok()?;
            let needed = bool::try_from(changed.get("finger-needed")?.try_clone().ok()?).ok()?;
            Some(Event::FingerNeeded(needed))
        }
        (FPRINT, FPRINT_DEVICE, "VerifyStatus") => {
            let (result, done): (String, bool) = body.deserialize().ok()?;
            println!("fingerprint: {result} done={done}");
            // Timeouts, cancelled prompts and reader errors all count as no match.
            done.then(|| Event::FingerprintResult {
                matched: result == "verify-match",
            })
        }
        (UPOWER, PROPERTIES, "PropertiesChanged") => Some(Event::PowerChanged),
        (LOGIND, LOGIND_MANAGER, "PrepareForSleep") => {
            let starting: bool = body.deserialize().ok()?;
            Some(if starting { Event::Sleep } else { Event::Wake })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_status(sender: &str, result: &str, done: bool) -> Message {
        Message::signal(
            "/net/reactivated/Fprint/Device/0",
            FPRINT_DEVICE,
            "VerifyStatus",
        )
        .sender(sender)
        .build(&(result, done))
        .unwrap()
    }

    fn owner_changed(sender: &str, new: &str) -> Message {
        Message::signal("/org/freedesktop/DBus", DBUS, "NameOwnerChanged")
            .sender(sender)
            .build(&(FPRINT, "", new))
            .unwrap()
    }

    #[test]
    fn results_count_only_from_the_real_service() {
        let mut owners = HashMap::new();
        let message = verify_status(":1.5", "verify-match", true);
        assert_eq!(decode(&message, &mut owners), None);
        decode(&owner_changed(":1.9", ":1.5"), &mut owners);
        assert_eq!(decode(&message, &mut owners), None, "faked owner change");
        decode(&owner_changed(DBUS, ":1.5"), &mut owners);
        assert_eq!(
            decode(&message, &mut owners),
            Some(Event::FingerprintResult { matched: true })
        );
        for (result, done, want) in [
            (
                "verify-no-match",
                true,
                Some(Event::FingerprintResult { matched: false }),
            ),
            (
                "verify-disconnected",
                true,
                Some(Event::FingerprintResult { matched: false }),
            ),
            ("verify-retry-scan", false, None),
        ] {
            assert_eq!(
                decode(&verify_status(":1.5", result, done), &mut owners),
                want
            );
        }
        assert_eq!(
            decode(&owner_changed(DBUS, ""), &mut owners),
            Some(Event::FingerNeeded(false))
        );
        assert_eq!(decode(&message, &mut owners), None, "owner is gone");
    }
}
