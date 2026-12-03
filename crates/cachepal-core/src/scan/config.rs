use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SystemLoad {
    pub cpu: f64,
    pub memory: f64,
    pub disk_io: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AdaptiveConfig {
    pub worker_count: usize,
    pub batch_size: usize,
    pub max_depth: usize,
    pub use_dirindex: bool,
}

impl AdaptiveConfig {
    pub fn recommend(load: SystemLoad, dirindex_available: bool) -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let mut workers = if load.cpu > 0.7 {
            (cpus / 4).max(1)
        } else if load.cpu > 0.4 {
            (cpus / 2).max(2)
        } else {
            cpus
        };
        if load.memory > 0.8 || load.disk_io > 0.8 {
            workers = (workers / 2).max(1);
        }
        Self {
            worker_count: workers.min(8),
            batch_size: if load.memory > 0.8 { 500 } else { 1000 },
            max_depth: if load.memory > 0.8 { 5 } else { 8 },
            use_dirindex: dirindex_available,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanKind {
    Disk,
    Duplicate,
    LargeFile,
    Project,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanStrategy {
    pub mode: String,
    pub use_dirindex: bool,
    pub worker_count: usize,
    pub batch_size: usize,
    pub max_depth: usize,
}

#[derive(Debug, Default)]
pub struct Optimizer {
    history: BTreeMap<String, (Duration, i64)>,
}

impl Optimizer {
    pub fn record(&mut self, path: impl Into<String>, duration: Duration, files: i64) {
        self.history.insert(path.into(), (duration, files));
        while self.history.len() > 1000 {
            let key = self.history.keys().next().cloned();
            if let Some(k) = key {
                self.history.remove(&k);
            }
        }
    }
    pub fn estimate(&self, path: &str) -> Option<Duration> {
        self.history.get(path).map(|(d, _)| *d)
    }
    pub fn strategy(
        &self,
        roots: &[String],
        min_bytes: i64,
        dirindex_available: bool,
    ) -> ScanStrategy {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        ScanStrategy {
            mode: if cfg!(target_os = "macos") && roots.len() == 1 {
                "hybrid"
            } else {
                "full"
            }
            .into(),
            use_dirindex: dirindex_available,
            worker_count: cpus.min(8),
            batch_size: if min_bytes > 1 << 30 { 500 } else { 1000 },
            max_depth: if min_bytes > 1 << 30 { 6 } else { 8 },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Priority {
    Interactive,
    Background,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobState {
    Queued,
    Running,
    Cancelled,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobStatus {
    pub id: String,
    pub kind: ScanKind,
    pub priority: Priority,
    pub state: JobState,
    pub queue_position: usize,
}

#[derive(Debug, Default)]
pub struct Scheduler {
    jobs: BTreeMap<String, JobStatus>,
    next_id: u64,
}

impl Scheduler {
    pub fn submit(&mut self, kind: ScanKind, priority: Priority) -> String {
        self.next_id += 1;
        let id = format!("scan-{}", self.next_id);
        self.jobs.insert(
            id.clone(),
            JobStatus {
                id: id.clone(),
                kind,
                priority,
                state: JobState::Queued,
                queue_position: self.jobs.len(),
            },
        );
        id
    }
    pub fn start(&mut self, id: &str) {
        if let Some(j) = self.jobs.get_mut(id) {
            j.state = JobState::Running;
            j.queue_position = 0;
        }
    }
    pub fn cancel(&mut self, id: &str) -> bool {
        if let Some(j) = self.jobs.get_mut(id) {
            j.state = JobState::Cancelled;
            true
        } else {
            false
        }
    }
    pub fn complete(&mut self, id: &str) {
        if let Some(j) = self.jobs.get_mut(id) {
            j.state = JobState::Completed;
        }
    }
    pub fn status(&self, id: &str) -> Option<JobStatus> {
        self.jobs.get(id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn high_load_reduces_workers() {
        let idle = AdaptiveConfig::recommend(
            SystemLoad {
                cpu: 0.1,
                memory: 0.1,
                disk_io: 0.1,
            },
            false,
        );
        let busy = AdaptiveConfig::recommend(
            SystemLoad {
                cpu: 0.9,
                memory: 0.9,
                disk_io: 0.9,
            },
            false,
        );
        assert!(busy.worker_count <= idle.worker_count);
    }
    #[test]
    fn scheduler_lifecycle() {
        let mut s = Scheduler::default();
        let id = s.submit(ScanKind::Disk, Priority::Interactive);
        s.start(&id);
        assert_eq!(s.status(&id).unwrap().state, JobState::Running);
        assert!(s.cancel(&id));
    }
}
