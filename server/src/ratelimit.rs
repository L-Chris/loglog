//! 进程内固定窗口限流：按项目和来源 IP 分别计数，每分钟一个窗口。
//! 单实例部署足够；多实例需要外部共享存储（首版不做）。

use std::collections::HashMap;
use std::sync::Mutex;

pub const KIND_IP: u8 = 0;
pub const KIND_PROJECT: u8 = 1;

#[derive(Default)]
pub struct RateLimiter {
    windows: Mutex<HashMap<(u8, String), (i64, u32)>>,
}

impl RateLimiter {
    /// 通过返回 Ok；超限返回 Err(建议 Retry-After 秒数)。
    pub fn check(&self, kind: u8, key: &str, limit: u32, now_secs: i64) -> Result<(), u64> {
        if limit == 0 {
            return Ok(()); // 0 表示不限
        }
        let window = now_secs.div_euclid(60);
        let mut map = self.windows.lock().unwrap();
        if map.len() > 4096 {
            map.retain(|_, (w, _)| *w >= window - 1);
        }
        let entry = map.entry((kind, key.to_string())).or_insert((window, 0));
        if entry.0 != window {
            *entry = (window, 0);
        }
        if entry.1 >= limit {
            return Err((60 - now_secs.rem_euclid(60)).max(1) as u64);
        }
        entry.1 += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_window() {
        let rl = RateLimiter::default();
        assert!(rl.check(KIND_IP, "a", 2, 100).is_ok());
        assert!(rl.check(KIND_IP, "a", 2, 101).is_ok());
        let err = rl.check(KIND_IP, "a", 2, 102).unwrap_err();
        assert_eq!(err, 18); // 窗口 100..119 的剩余秒数
        assert!(rl.check(KIND_IP, "a", 2, 120).is_ok());
        assert!(rl.check(KIND_IP, "b", 2, 102).is_ok());
        assert!(rl.check(KIND_PROJECT, "a", 2, 102).is_ok());
    }
}
