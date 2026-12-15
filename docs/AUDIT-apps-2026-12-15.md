# Default apps audit, 2026-12-15

Seen on the phone: the visible `.desktop` entries, Denial's app workspace (`out/apps/denial-apps/apps`), and the
installed packages.

## What Denial ships

Calls, Camera, Clock, Messages, Sensors, Settings (and a polkit agent with no window). Ours on top: Gallery (CMF),
our Clock tabs, Steam Play.

## Installed from elsewhere

- **Linux:** Amberol (music), Files (Nautilus), Htop, kitty, Steam, Firefox (desktop, hidden).
- **Android (Droidloom):** Calendar, Firefox for Android, Bitwarden, Signal, Telegram, WhatsApp, YouTube, YT Music,
  TikTok, banking apps, DAVx⁵, Aurora Store, Play Store.
- **Services without an app:** `weatherd` (the home clock's weather).

## Missing, ranked

| # | App | Why | Size |
|---|---|---|---|
| 1 | Calculator | Every phone has one; nothing installed | Small: GPUI, one screen, our dot look |
| 2 | Weather | `weatherd` already has the data; only the home clock shows it | Small to medium |
| 3 | Notes | Nothing for quick text | Small: plain files in `~/Documents/Notes` |
| 4 | Contacts | Calls and Messages show numbers only; there is no address book app | Medium: needs the store Calls uses |
| 5 | Voice recorder | Microphone works; no app | Small (PipeWire capture to Opus) |
| 6 | Torch | No quick way to the flash LED | Small: a quick tile, not an app |
| 7 | Documents (PDF) | No PDF viewer | Install `papers` or `evince`, then theme |
| 8 | Video player | Gallery shows stills only | Install `mpv`/`showtime`, or video in the Gallery |
| 9 | Text editor | kitty only | Install `gnome-text-editor`, or let Notes open any text file |
| 10 | Maps | None (Android Organic Maps through Droidloom works without new code) | Android app |

Not needed: an app store for Linux apps (installs go through the scripts here), email (an Android app covers it).

## Proposed order

Calculator, Weather, Notes, Torch tile, Recorder, then Contacts. Each is a GPUI app in the Gallery's mould (dot icon,
orange accent by default, its own settings), installed by a `tools/install-<app>.sh`. 7 to 10 are packages to install
and theme, or Android apps.
