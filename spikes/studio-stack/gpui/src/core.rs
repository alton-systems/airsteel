// SPDX-License-Identifier: GPL-3.0-or-later
//! The WebSocket to the core, the same for the three front ends.

use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use serde_json::Value;
use tungstenite::protocol::Role;
use tungstenite::{Message, WebSocket};

/// Writes to the core, from the interface's thread.
#[derive(Clone, Default)]
pub struct Core(Arc<Mutex<Option<WebSocket<TcpStream>>>>);

impl Core {
    /// Connects, and again if the core goes away, on a thread of its own.
    pub fn connect() -> (Self, UnboundedReceiver<Value>) {
        let core = Self::default();
        let (sender, receiver) = unbounded();
        let writer = core.clone();
        std::thread::spawn(move || {
            while !sender.is_closed() {
                // An error here is the core not being there, or gone.
                let _ = writer.read(&sender);
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        (core, receiver)
    }

    fn read(&self, sender: &UnboundedSender<Value>) -> Result<(), Box<dyn std::error::Error>> {
        let stream = TcpStream::connect("127.0.0.1:7878")?;
        stream.set_nodelay(true)?;
        let (mut socket, _) = tungstenite::client("ws://127.0.0.1:7878", stream)?;
        let write_half = socket.get_ref().try_clone()?;
        *self.0.lock().unwrap() = Some(WebSocket::from_raw_socket(write_half, Role::Client, None));
        loop {
            if let Message::Text(text) = socket.read()? {
                sender.unbounded_send(serde_json::from_str(&text)?)?;
            }
        }
    }

    pub fn send(&self, message: Value) {
        if let Some(socket) = &mut *self.0.lock().unwrap() {
            // If the core is gone, the reading thread finds out too.
            let _ = socket.send(Message::text(message.to_string()));
        }
    }
}
