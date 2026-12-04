//! 系统资源常驻采样：按源独立调度、需求驱动（mangodisk 架构移植）。
//!
//! 分层：policy（需求登记）→ schedule（节流与截止时间）→ dispatch（有界派发）
//! → workers（平台读取器持有原生资源）→ reading（带时间戳的观测）→
//! coordinator（代际检查与发布）→ presentation（合并发布，与采样解耦）。

pub mod policy;
pub mod reading;
pub mod schedule;
pub mod workers;
pub mod coordinator;
pub mod dispatch;

pub use coordinator::{Coordinator, SamplingDiagnostics};
pub use dispatch::PollingWorkers;
pub use policy::{GlobalDemand, SourceKind};
pub use reading::Observed;
pub use schedule::SamplingSlot;
pub use workers::{Completion, Request, ResidentReading, SamplingEvent, Worker};
