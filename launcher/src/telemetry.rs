//! Observations from this supervisor's current child and its own log segment.
//! These never verify internet reachability or infer player counts.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Observation {
    pub ready: bool,
    pub failed: bool,
    pub current_map: Option<String>,
    pending_map: Option<String>,
}
impl Observation {
    pub fn line(&mut self, line: &str) {
        if line.contains("LogLoad: LoadMap:") {
            self.ready = false;
            self.current_map = None;
            self.pending_map = None;
            if let Some(start) = line.find("/Game/CustomMaps/UGC") {
                let value = &line[start + "/Game/CustomMaps/".len()..];
                let id: String = value
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect();
                if id.starts_with("UGC")
                    && !id[3..].is_empty()
                    && id[3..].bytes().all(|b| b.is_ascii_digit())
                {
                    self.pending_map = Some(id);
                }
            } else if line.contains("datacenter") {
                self.pending_map = Some("datacenter".into());
            }
        }
        if line.contains("PavlovLog: StartPlay was called") && !self.failed {
            self.ready = self.pending_map.is_some();
            self.current_map = self.pending_map.clone();
        }
        if line.contains("=== Critical error: ===")
            || line.contains("LogCore: Fatal error!")
            || line.contains("Unhandled Exception: SIGSEGV")
        {
            self.failed = true;
            self.ready = false;
            self.current_map = None;
        }
    }
    pub fn game_status(&self, running: bool) -> &'static str {
        if !running || self.failed {
            "offline"
        } else if self.ready {
            "online"
        } else {
            "unknown"
        }
    }
}
pub struct LogReader {
    offset: u64,
    pending: String,
    pub observation: Observation,
}
impl LogReader {
    pub fn new(offset: u64) -> Self {
        Self {
            offset,
            pending: String::new(),
            observation: Observation::default(),
        }
    }
    pub fn poll(&mut self, path: &Path) -> std::io::Result<()> {
        let mut f = fs::File::open(path)?;
        if f.metadata()?.len() < self.offset {
            // Log replacement cannot inherit readiness from the previous stream.
            self.offset = 0;
            self.pending.clear();
            self.observation = Observation::default();
        }
        f.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = Vec::new();
        f.take(1_048_576).read_to_end(&mut bytes)?;
        self.offset += bytes.len() as u64;
        self.pending.push_str(&String::from_utf8_lossy(&bytes));
        if let Some(end) = self.pending.rfind('\n') {
            let complete: String = self.pending.drain(..=end).collect();
            for line in complete.lines() {
                self.observation.line(line);
            }
        }
        if self.pending.len() > 65536 {
            self.pending.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loaded_map_is_observed_and_travel_crash_or_exit_never_stays_online() {
        let mut o = Observation::default();
        assert_eq!(o.game_status(true), "unknown");
        o.line("LogLoad: LoadMap: /Game/Maps/ServerIdle?Name=Player");
        o.line("PavlovLog: StartPlay was called");
        assert_eq!(o.game_status(true), "unknown");
        o.line("LogLoad: LoadMap: /Game/CustomMaps/UGC1773275497/town/br_town?game=CUSTOM");
        assert_eq!(o.game_status(true), "unknown");
        o.line("PavlovLog: StartPlay was called");
        assert_eq!(o.game_status(true), "online");
        assert_eq!(o.current_map.as_deref(), Some("UGC1773275497"));
        assert_eq!(o.game_status(false), "offline");
        o.line("LogLoad: LoadMap: /Game/Maps/datacenter");
        assert_eq!(o.game_status(true), "unknown");
        assert_eq!(o.current_map, None);
        o.line("PavlovLog: StartPlay was called");
        assert_eq!(o.current_map.as_deref(), Some("datacenter"));
        o.line("Unhandled Exception: SIGSEGV: invalid attempt to read memory at address 0x44");
        o.line("PavlovLog: StartPlay was called");
        assert_eq!(o.game_status(true), "offline");
        assert_eq!(o.current_map, None);
    }
    #[test]
    fn only_current_log_segment_counts_and_partial_lines_are_supported() {
        let folder =
            std::env::temp_dir().join(format!("commons-telemetry-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("server.log");
        fs::write(&file, "PavlovLog: StartPlay was called\n").unwrap();
        let offset = fs::metadata(&file).unwrap().len();
        let mut reader = LogReader::new(offset);
        reader.poll(&file).unwrap();
        assert!(!reader.observation.ready);
        use std::io::Write;
        let mut f = fs::OpenOptions::new().append(true).open(&file).unwrap();
        write!(
            f,
            "LogLoad: LoadMap: /Game/CustomMaps/UGC123/map\nPavlovLog: StartPlay was"
        )
        .unwrap();
        reader.poll(&file).unwrap();
        assert!(!reader.observation.ready);
        writeln!(f, " called").unwrap();
        reader.poll(&file).unwrap();
        assert!(reader.observation.ready);
        assert_eq!(reader.observation.current_map.as_deref(), Some("UGC123"));
        fs::write(&file, "new run\n").unwrap();
        reader.poll(&file).unwrap();
        assert!(!reader.observation.ready);
        drop(f);
        fs::remove_dir_all(folder).unwrap();
    }
}
