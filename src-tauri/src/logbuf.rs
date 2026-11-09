use chrono::Utc;
use serde::Serialize;
use std::collections::VecDeque;

pub const LOG_CAPACITY: usize = 500;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub seq: u64,
    pub ts: i64,
    pub stream: String,
    pub line: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEvent {
    pub source_type: String,
    pub source_id: String,
    #[serde(flatten)]
    pub entry: LogEntry,
}

#[derive(Debug)]
pub struct RingBuffer {
    capacity: usize,
    next_seq: u64,
    lines: VecDeque<LogEntry>,
}

impl RingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            next_seq: 1,
            lines: VecDeque::with_capacity(capacity.min(1024)),
        }
    }

    pub fn push(&mut self, stream: &str, line: impl Into<String>) -> LogEntry {
        let entry = LogEntry {
            seq: self.next_seq,
            ts: Utc::now().timestamp_millis(),
            stream: stream.to_string(),
            line: line.into(),
        };
        self.next_seq = self.next_seq.wrapping_add(1);
        self.lines.push_back(entry.clone());
        while self.lines.len() > self.capacity {
            self.lines.pop_front();
        }
        entry
    }

    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.lines.iter().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn last(&self) -> Option<&LogEntry> {
        self.lines.back()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_tail() {
        let mut ring = RingBuffer::new(3);
        for i in 0..5 {
            ring.push("stdout", format!("line {i}"));
        }
        let lines = ring.snapshot();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].line, "line 2");
        assert_eq!(lines[2].line, "line 4");
        assert_eq!(lines[2].seq, 5);
    }

    #[test]
    fn clear_keeps_increasing_sequence() {
        let mut ring = RingBuffer::new(2);
        ring.push("stdout", "a");
        ring.clear();
        let entry = ring.push("stderr", "b");
        assert_eq!(entry.seq, 2);
    }
}
