use crate::link::Cmd;
use futures_util::StreamExt;
use std::sync::mpsc::Sender;
use zbus::{Connection, OwnedObjectPath, Proxy};

pub async fn watch_lock(tx: Sender<Cmd>) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let user = Proxy::new(
        &bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1/user/self",
        "org.freedesktop.login1.User",
    )
    .await?;
    let (_, session): (String, OwnedObjectPath) = user.get_property("Display").await?;
    let session = Proxy::new(
        &bus,
        "org.freedesktop.login1",
        session,
        "org.freedesktop.login1.Session",
    )
    .await?;
    let mut changes = session.receive_property_changed::<bool>("LockedHint").await;
    let _ = tx.send(Cmd::Locked(session.get_property("LockedHint").await?));
    while let Some(c) = changes.next().await {
        if tx.send(Cmd::Locked(c.get().await?)).is_err() {
            break;
        }
    }
    Ok(())
}
