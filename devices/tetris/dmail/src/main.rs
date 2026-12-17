//! tetris-dmail: phonewave's `org.dmail` on the CMF Phone 1's system bus, for Denial's apps and Droidloom.
//! phonewave's dmail has no MediaTek modem support and is off here; this serves the parts of its API that
//! this phone can back: Location1 from the GNSS engine (`location`) and Voice1 from ModemManager (`voice`).
mod location;
mod voice;

pub const PATH: &str = "/org/dmail";

fn main() -> zbus::Result<()> {
    let mm = zbus::blocking::Connection::system()?;
    let book = voice::Book::load(Some(voice::LOG.into()));
    let conn = zbus::blocking::connection::Builder::system()?
        .name("org.dmail")?
        .serve_at(PATH, location::Location::new())?
        .serve_at(PATH, voice::Voice::new(mm.clone(), book))?
        .build()?;
    eprintln!("tetris-dmail: serving org.dmail (Location1, Voice1)");
    let server = conn.clone();
    std::thread::spawn(move || voice::run(server, mm));
    location::run(conn)
}
