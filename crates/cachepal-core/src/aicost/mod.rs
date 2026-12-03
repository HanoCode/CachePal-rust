//! token 用量按用户配置的模型单价折算成估算花费。
//!
//! 只读纯计算：不访问网络、不读取凭证、不产生删除。未配置单价的模型进入
//! Unpriced，绝不用 0 冒充已计价，也不把订阅制工具的 token 折算成账单金额。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default, rename = "cacheRead")]
    pub cache_read: f64,
    #[serde(default, rename = "cacheWrite")]
    pub cache_write: f64,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tokens {
    #[serde(default)]
    pub input: i64,
    #[serde(default)]
    pub output: i64,
    #[serde(default, rename = "cacheRead")]
    pub cache_read: i64,
    #[serde(default, rename = "cacheWrite")]
    pub cache_write: i64,
}

impl Tokens {
    pub fn total(&self) -> i64 {
        self.input + self.output + self.cache_read + self.cache_write
    }
    pub fn add(&mut self, o: Tokens) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
    }
}

impl Price {
    /// 每百万 token 单价计算一次用量；推理 token 已含在 output 内，不重复计算。
    pub fn cost(&self, t: Tokens) -> f64 {
        (t.input as f64 * self.input
            + t.output as f64 * self.output
            + t.cache_read as f64 * self.cache_read
            + t.cache_write as f64 * self.cache_write)
            / 1e6
    }
}

/// 归一化模型 id：小写、去空白、去掉 `[1m]` 之类的变体后缀。仅用于价目匹配。
pub fn normalize(model: &str) -> String {
    let m = model.trim().to_ascii_lowercase();
    if let Some(i) = m.find('[')
        && i > 0
    {
        return m[..i].trim().to_string();
    }
    m
}

/// 精确匹配 → 最长前缀匹配；找不到返回 None，调用方必须计入 Unpriced。
pub fn lookup(model: &str, prices: &HashMap<String, Price>) -> Option<Price> {
    let key = normalize(model);
    if key.is_empty() {
        return None;
    }
    if let Some(p) = prices.get(&key) {
        return Some(*p);
    }
    let mut best: Option<&String> = None;
    for candidate in prices.keys() {
        let c = normalize(candidate);
        if c.len() < 2 || c == key {
            continue;
        }
        if key.starts_with(&c)
            && best.is_none_or(|b| c.len() > normalize(b).len())
        {
            best = Some(candidate);
        }
    }
    best.and_then(|b| prices.get(b).copied())
}

/// 把设置里的价目表转成以归一化 id 为键的查找表；重复键后写入者生效（确定性）。
pub fn table(prices: &HashMap<String, Price>) -> HashMap<String, Price> {
    let mut out = HashMap::with_capacity(prices.len());
    let mut keys: Vec<_> = prices.keys().cloned().collect();
    keys.sort();
    for k in keys {
        if let Some(p) = prices.get(&k) {
            out.insert(normalize(&k), *p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_sums_all_tokens() {
        let p = Price {
            input: 3.0,
            output: 15.0,
            cache_read: 0.3,
            cache_write: 3.75,
        };
        let got = p.cost(Tokens {
            input: 1_000_000,
            output: 1_000_000,
            cache_read: 1_000_000,
            cache_write: 1_000_000,
        });
        let want = 3.0 + 15.0 + 0.3 + 3.75;
        assert!((got - want).abs() < 1e-9);
    }

    #[test]
    fn lookup_exact_prefix_and_case() {
        let mut raw = HashMap::new();
        raw.insert(
            "claude-sonnet-5-5".to_string(),
            Price {
                input: 3.0,
                ..Price::default()
            },
        );
        raw.insert(
            "gpt-6".to_string(),
            Price {
                input: 2.0,
                ..Price::default()
            },
        );
        let prices = table(&raw);
        for m in [
            "claude-sonnet-5-5",
            "Claude-Sonnet-5-5",
            "claude-sonnet-5-5[1m]",
            "claude-sonnet-5-5-20260101",
        ] {
            assert!(lookup(m, &prices).is_some(), "{m}");
        }
        assert!(lookup("claude-opus-5-5", &prices).is_none());
        assert!(lookup("", &prices).is_none());
    }

    #[test]
    fn tokens_add_and_total() {
        let mut total = Tokens::default();
        total.add(Tokens {
            input: 1,
            output: 2,
            cache_read: 3,
            cache_write: 4,
        });
        total.add(Tokens {
            input: 10,
            output: 20,
            cache_read: 30,
            cache_write: 40,
        });
        assert_eq!(total.total(), 110);
        assert_eq!(total.input, 11);
        assert_eq!(total.output, 22);
        assert_eq!(total.cache_read, 33);
        assert_eq!(total.cache_write, 44);
    }
}
