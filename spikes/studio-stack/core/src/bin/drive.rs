// SPDX-License-Identifier: GPL-3.0-or-later
//! Real X11 input (XTEST), the same for every front end, and a latency
//! measured from outside: from the key to the pixels on the screen.
//!
//!   drive drag X Y AMPLITUDE MS   drags up and down, 250 moves a second
//!   drive click X Y
//!   drive keys COUNT GAP_MS       types, for the latency measured inside
//!   drive latency X Y W H COUNT   types, and prints the ms until that part
//!                                 of the screen changes, one a line
//!
//! It stops if the active window isn't one of the spike's: what it types must
//! never reach anything else.

use std::thread::sleep;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, ImageFormat, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const BACKSPACE: u32 = 0xff08;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Drive {
    conn: RustConnection,
    root: u32,
    /// A letter and what deletes it, in turns: the text stays where it was.
    keys: [u8; 2],
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n: Vec<i64> = args[1..].iter().map(|a| a.parse()).collect::<std::result::Result<_, _>>()?;
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let keys = [keycode(&conn, 'm' as u32)?, keycode(&conn, BACKSPACE)?];
    let drive = Drive { conn, root, keys };
    let done = match (args[0].as_str(), &n[..]) {
        ("drag", &[x, y, amplitude, ms]) => drive.drag(x, y, amplitude, ms),
        ("click", &[x, y]) => {
            drive.check_window()?;
            drive.move_to(x, y)?;
            sleep(Duration::from_millis(50));
            drive.send(BUTTON_PRESS_EVENT, 1)?;
            sleep(Duration::from_millis(30));
            drive.send(BUTTON_RELEASE_EVENT, 1)
        }
        ("keys", &[count, gap]) => {
            for i in 0..count {
                drive.check_window()?;
                drive.tap(i)?;
                sleep(Duration::from_millis(gap as u64));
            }
            Ok(())
        }
        ("latency", &[x, y, w, h, count]) => drive.latency([x, y, w, h], count),
        _ => Err("see the top of drive.rs".into()),
    };
    // An answer means the server has taken all of it, the last release too.
    drive.conn.get_input_focus()?.reply()?;
    done
}

fn keycode(conn: &RustConnection, keysym: u32) -> Result<u8> {
    let setup = conn.setup();
    let (min, count) = (setup.min_keycode, setup.max_keycode - setup.min_keycode + 1);
    let map = conn.get_keyboard_mapping(min, count)?.reply()?;
    let per_key = map.keysyms_per_keycode as usize;
    let index = map.keysyms.chunks(per_key).position(|k| k[0] == keysym);
    Ok(min + index.ok_or("no such key")? as u8)
}

impl Drive {
    fn send(&self, event: u8, detail: u8) -> Result<()> {
        self.conn.xtest_fake_input(event, detail, 0, self.root, 0, 0, 0)?;
        Ok(self.conn.flush()?)
    }

    /// An error unless a spike's window, and no other, would get the input.
    fn check_window(&self) -> Result<()> {
        let atom = |name: &str| -> Result<u32> {
            Ok(self.conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
        };
        let get = |window, property| -> Result<_> {
            Ok(self.conn.get_property(false, window, property, 0u32, 0, 64)?.reply()?)
        };
        let active = get(self.root, atom("_NET_ACTIVE_WINDOW")?)?;
        let window = active.value32().and_then(|mut ids| ids.next()).ok_or("no active window")?;
        let name = get(window, atom("_NET_WM_NAME")?)?.value;
        if name.starts_with(b"spike-") {
            return Ok(());
        }
        Err(format!("the active window is {:?}", String::from_utf8_lossy(&name)).into())
    }

    fn move_to(&self, x: i64, y: i64) -> Result<()> {
        let (x, y) = (x as i16, y as i16);
        self.conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, 0, self.root, x, y, 0)?;
        Ok(self.conn.flush()?)
    }

    fn tap(&self, i: i64) -> Result<()> {
        let key = self.keys[i as usize % 2];
        self.send(KEY_PRESS_EVENT, key)?;
        self.send(KEY_RELEASE_EVENT, key)
    }

    fn drag(&self, x: i64, y: i64, amplitude: i64, ms: i64) -> Result<()> {
        self.check_window()?;
        self.move_to(x, y)?;
        sleep(Duration::from_millis(100));
        self.send(BUTTON_PRESS_EVENT, 1)?;
        let start = Instant::now();
        let mut result = Ok(());
        while start.elapsed().as_millis() < ms as u128 {
            let phase = start.elapsed().as_secs_f64() * std::f64::consts::TAU / 1.5;
            result = self.check_window();
            if result.is_err() {
                break;
            }
            self.move_to(x, y - (phase.sin() * amplitude as f64) as i64)?;
            sleep(Duration::from_millis(4));
        }
        // Whatever happened, the button doesn't stay down.
        self.send(BUTTON_RELEASE_EVENT, 1)?;
        result
    }

    fn pixels(&self, [x, y, w, h]: [i64; 4]) -> Result<Vec<u8>> {
        let (x, y, w, h) = (x as i16, y as i16, w as u16, h as u16);
        let image = self.conn.get_image(ImageFormat::Z_PIXMAP, self.root, x, y, w, h, !0)?;
        Ok(image.reply()?.data)
    }

    fn latency(&self, area: [i64; 4], count: i64) -> Result<()> {
        for i in 0..count {
            // Not a multiple of the refresh, so that keys fall anywhere in a frame.
            sleep(Duration::from_millis(180 + (i as u64 * 7) % 23));
            self.check_window()?;
            let before = self.pixels(area)?;
            let start = Instant::now();
            self.tap(i)?;
            loop {
                if self.pixels(area)? != before {
                    println!("{:.2}", start.elapsed().as_secs_f64() * 1000.0);
                    break;
                }
                if start.elapsed() > Duration::from_secs(1) {
                    println!("nan");
                    break;
                }
            }
        }
        Ok(())
    }
}
