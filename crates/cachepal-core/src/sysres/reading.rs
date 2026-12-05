//! 每次观测的采集时刻，独立于同一 worker 内的后续读取。
//!
//! 移植自 CachePal `sampling_reading.rs`：freshness 用观测自己的时间戳
//! 和原生调用时长判定，过期结果不能伪装成新数据。

use std::time::Instant;

/// 带采集时间的观测值。
#[derive(Debug, Clone)]
pub struct Observed<T> {
    pub value: T,
    pub sampled_at_ms: u64,
    pub duration_ms: u64,
}

impl<T> Observed<T> {
    pub fn read(read: impl FnOnce() -> T, timestamp_ms: u64) -> Self {
        let started = Instant::now();
        let value = read();
        Self {
            value,
            sampled_at_ms: timestamp_ms,
            duration_ms: started.elapsed().as_millis() as u64,
        }
    }

    /// 结果是否仍然新鲜：观测时刻不超前于当前时间、在寿命内、且原生调用
    /// 本身没有超过寿命（慢查询不能把陈旧数据洗成新数据）。
    pub fn fresh(&self, now_ms: u64, lifetime_ms: u64) -> bool {
        now_ms >= self.sampled_at_ms
            && now_ms - self.sampled_at_ms <= lifetime_ms
            && self.duration_ms <= lifetime_ms
    }
}

impl<T> Observed<Option<T>> {
    /// None 表示未请求枚举，不是空列表。
    pub fn into_optional(self) -> Option<Observed<T>> {
        self.value.map(|value| Observed {
            value,
            sampled_at_ms: self.sampled_at_ms,
            duration_ms: self.duration_ms,
        })
    }
}

/// 一次可能失败的平台读取。
#[derive(Debug, Clone)]
pub struct ObservedResult<T, E> {
    pub value: Result<T, E>,
    pub sampled_at_ms: u64,
    pub duration_ms: u64,
}

/// 过期错误文案；与 CachePal 的结构化格式一致。
pub fn expired_error(
    now_ms: u64,
    sampled_at_ms: u64,
    duration_ms: u64,
    lifetime_ms: u64,
) -> String {
    format!(
        "sampling stage=validate reason=expired sampled_at_ms={sampled_at_ms} observed_at_ms={now_ms} duration_ms={duration_ms} freshness_ms={lifetime_ms}"
    )
}

/// 已失败的读取：原生错误保留原类型，过期用独立的 kind 字段区分。
#[derive(Debug, Clone)]
pub struct FailedReading<E> {
    pub kind: FailedKind,
    pub value: Result<(), E>,
    pub sampled_at_ms: u64,
    pub duration_ms: u64,
}

impl<E> FailedReading<E> {
    fn native(error: E, sampled_at_ms: u64, duration_ms: u64) -> Self {
        Self {
            kind: FailedKind::Native,
            value: Err(error),
            sampled_at_ms,
            duration_ms,
        }
    }
}

impl FailedReading<String> {
    fn expired(now_ms: u64, sampled_at_ms: u64, duration_ms: u64, lifetime_ms: u64) -> Self {
        Self {
            kind: FailedKind::Expired,
            value: Err(expired_error(
                now_ms,
                sampled_at_ms,
                duration_ms,
                lifetime_ms,
            )),
            sampled_at_ms,
            duration_ms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailedKind {
    /// 原生读取失败；保留原始错误语义（权限/不支持等不能被「过期」掩盖）。
    Native,
    /// 结果过期；原生调用成功但数据已陈旧。
    Expired,
}

/// 读取失败的两种来源：原生错误（带原类型）或过期（字符串原因）。
#[derive(Debug, Clone)]
pub enum ReadingFailure<E> {
    Native(FailedReading<E>),
    Expired(FailedReading<String>),
}

impl<E> ReadingFailure<E> {
    pub fn kind(&self) -> FailedKind {
        match self {
            Self::Native(_) => FailedKind::Native,
            Self::Expired(_) => FailedKind::Expired,
        }
    }
}

impl<T, E> ObservedResult<T, E> {
    pub fn fresh(&self, now_ms: u64, lifetime_ms: u64) -> bool {
        now_ms >= self.sampled_at_ms
            && now_ms - self.sampled_at_ms <= lifetime_ms
            && self.duration_ms <= lifetime_ms
    }

    pub fn read(read: impl FnOnce() -> Result<T, E>, timestamp_ms: u64) -> Self {
        let started = Instant::now();
        let value = read();
        Self {
            value,
            sampled_at_ms: timestamp_ms,
            duration_ms: started.elapsed().as_millis() as u64,
        }
    }

    /// 过期成功结果失效为错误；错误结果永远保留原始语义
    /// （权限/不支持等不能被「过期」掩盖）。
    pub fn result(self, now_ms: u64, lifetime_ms: u64) -> Result<T, ReadingFailure<E>> {
        let fresh = self.fresh(now_ms, lifetime_ms);
        match self.value {
            Err(e) => Err(ReadingFailure::Native(FailedReading::native(
                e,
                self.sampled_at_ms,
                self.duration_ms,
            ))),
            Ok(value) if fresh => Ok(value),
            Ok(_) => Err(ReadingFailure::Expired(FailedReading::expired(
                now_ms,
                self.sampled_at_ms,
                self.duration_ms,
                lifetime_ms,
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freshness_uses_the_observations_own_time_and_native_duration() {
        let make = |sampled_at_ms: u64, duration_ms: u64| ObservedResult::<i32, String> {
            value: Ok(42),
            sampled_at_ms,
            duration_ms,
        };
        assert!(make(1000, 0).result(6000, 5000).is_ok());
        assert!(make(1000, 0).result(6001, 5000).is_err());
        assert!(make(1000, 0).result(999, 5000).is_err());
        let slow: ObservedResult<i32, String> = ObservedResult {
            value: Ok(42),
            sampled_at_ms: 9000,
            duration_ms: 5001,
        };
        assert!(slow.result(9000, 5000).is_err());
    }

    #[test]
    fn expired_errors_never_lose_semantics() {
        let reading: ObservedResult<(), String> = ObservedResult {
            value: Err("access denied".into()),
            sampled_at_ms: 1000,
            duration_ms: 0,
        };
        let err = reading.result(20_000, 5000).unwrap_err();
        match &err {
            ReadingFailure::Native(f) => {
                assert!(f.value.as_ref().unwrap_err().contains("access denied"))
            }
            ReadingFailure::Expired(_) => panic!("原生错误不能被标记为过期"),
        }
    }

    #[test]
    fn into_optional_distinguishes_not_requested_from_empty() {
        let none: Observed<Option<i32>> = Observed {
            value: None,
            sampled_at_ms: 0,
            duration_ms: 0,
        };
        assert!(none.into_optional().is_none());
        let empty: Observed<Option<i32>> = Observed {
            value: Some(0),
            sampled_at_ms: 0,
            duration_ms: 0,
        };
        assert!(empty.into_optional().is_some());
    }
}
