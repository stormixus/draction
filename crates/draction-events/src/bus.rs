use crate::Envelope;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub struct EventBus {
    tx: broadcast::Sender<Envelope>,
    buffer: Arc<Mutex<VecDeque<Envelope>>>,
    buffer_capacity: usize,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self {
            tx,
            buffer: Arc::new(Mutex::new(VecDeque::new())),
            buffer_capacity: capacity,
        }
    }

    pub fn emit(&self, envelope: Envelope) {
        // Add to buffer for replay on reconnect.
        {
            let mut buf = self.buffer.lock().unwrap();
            buf.push_back(envelope.clone());
            // Keep buffer size bounded.
            if buf.len() > self.buffer_capacity {
                buf.pop_front();
            }
        }

        let _ = self.tx.send(envelope);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Envelope> {
        self.tx.subscribe()
    }

    /// Get buffered events since a specific event ID (exclusive).
    /// Returns None if the event_id is not found in the buffer.
    pub fn get_events_since(&self, event_id: &str) -> Option<Vec<Envelope>> {
        let buf = self.buffer.lock().unwrap();

        // Find the position of the event_id in the buffer.
        let pos = buf
            .iter()
            .position(|e| {
                e.payload.get("eventId").and_then(|v| v.as_str()) == Some(event_id)
            })?;

        // Return all events after that position.
        Some(buf.iter().skip(pos + 1).cloned().collect())
    }

    /// Get all buffered events (for clients connecting without a since parameter).
    pub fn get_all_buffered(&self) -> Vec<Envelope> {
        let buf = self.buffer.lock().unwrap();
        buf.iter().cloned().collect()
    }
}