//! tetris-dmail: phonewave's `org.dmail` on the CMF Phone 1's system bus, for Denial's apps and Droidloom.
//! phonewave's dmail has no MediaTek modem support and is off here; this serves the parts of its API that
//! this phone can back: Location1 from the GNSS engine (`location`), Voice1 from ModemManager (`voice`), and
//! Messages1 (SMS, stored in `sms`) with Modem1 from ModemManager (`messages`), and Data1 from NetworkManager (`data`).
mod data;
mod location;
mod messages;
mod sms;
mod voice;

pub const PATH: &str = "/org/dmail";

fn main() -> zbus::Result<()> {
    let mm = zbus::blocking::Connection::system()?;
    let book = voice::Book::load(Some(voice::LOG.into()));
    let store = std::sync::Arc::new(std::sync::Mutex::new(sms::Store::load(Some(sms::FILE.into()))));
    let enabled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(data::load_enabled(data::FILE)));
    let conn = zbus::blocking::connection::Builder::system()?
        .name("org.dmail")?
        .serve_at(PATH, location::Location::new())?
        .serve_at(PATH, voice::Voice::new(mm.clone(), book))?
        .serve_at(PATH, messages::Messages::new(mm.clone(), store.clone()))?
        .serve_at(PATH, messages::Modem::new(mm.clone()))?
        .serve_at(PATH, data::Data::new(mm.clone(), enabled.clone()))?
        .build()?;
    eprintln!("tetris-dmail: serving org.dmail (Location1, Voice1, Messages1, Modem1, Data1)");
    let server = conn.clone();
    let (server2, mm2) = (server.clone(), mm.clone());
    let (server3, mm3) = (server.clone(), mm.clone());
    std::thread::spawn(move || voice::run(server, mm));
    std::thread::spawn(move || data::run(server3, mm3, enabled));
    std::thread::spawn(move || messages::run(server2, mm2, store));
    location::run(conn)
}
