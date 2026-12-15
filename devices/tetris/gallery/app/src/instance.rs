//! One Gallery at a time, as Calls does it: the running Gallery owns `dev.tetris.Gallery` on the session bus, and
//! a second `tetris-gallery [--edit] [FILE]` (the screenshot preview, the launcher) hands its arguments and
//! activation token over and exits, so the running window shows the file and comes to the front.

use async_channel::Sender;
use futures_lite::future;
use zbus::fdo::RequestNameFlags;
use zbus::proxy;

pub const NAME: &str = "dev.tetris.Gallery";
const PATH: &str = "/dev/tetris/Gallery";

/// The arguments of a later start, and its xdg-activation token (empty when there is none).
pub type Open = (Vec<String>, String);

struct Opener(Sender<Open>);

#[zbus::interface(name = "dev.tetris.Gallery1")]
impl Opener {
    async fn open(&self, args: Vec<String>, activation_token: String) {
        let _ = self.0.send((args, activation_token)).await;
    }
}

#[proxy(interface = "dev.tetris.Gallery1", default_service = "dev.tetris.Gallery", default_path = "/dev/tetris/Gallery")]
trait Instance {
    fn open(&self, args: &[String], activation_token: &str) -> zbus::Result<()>;
}

/// Takes the bus name, or hands `args` to the Gallery already running and gives None.
/// Without a session bus the Gallery still runs, alone.
pub fn claim(args: &[String], opener: Sender<Open>) -> Option<Option<zbus::Connection>> {
    let claimed = future::block_on(async {
        let bus = zbus::connection::Builder::session()?.serve_at(PATH, Opener(opener))?.build().await?;
        bus.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into()).await?;
        Ok::<_, zbus::Error>(bus)
    });
    match claimed {
        Ok(bus) => Some(Some(bus)),
        Err(zbus::Error::NameTaken) => {
            let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
            let sent = future::block_on(async {
                let bus = zbus::Connection::session().await?;
                InstanceProxy::new(&bus).await?.open(args, &token).await
            });
            match sent {
                Ok(()) => None,
                Err(e) => {
                    eprintln!("tetris-gallery: handing over to the running Gallery: {e}");
                    Some(None)
                }
            }
        }
        Err(e) => {
            eprintln!("tetris-gallery: session bus: {e}");
            Some(None)
        }
    }
}
