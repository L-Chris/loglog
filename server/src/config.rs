//! 部署配置：项目、写入凭据、管理员凭据、允许来源与限流参数。
//! 配置来自 TOML 文件，少量字段可用环境变量覆盖（见 `Config::load`）。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Web,
    Rust,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Web => "web",
            Platform::Rust => "rust",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminConfig {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub web_write_key: Option<String>,
    #[serde(default)]
    pub rust_write_key: Option<String>,
    #[serde(default)]
    pub allowed_origins: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// 每项目每分钟允许的写入批次数。
    #[serde(default = "default_project_batches")]
    pub project_batches_per_minute: u32,
    /// 每来源 IP 每分钟允许的写入批次数（含无效凭据请求）。
    #[serde(default = "default_ip_batches")]
    pub ip_batches_per_minute: u32,
    /// 清理任务单条 DELETE 的最大行数。
    #[serde(default = "default_cleanup_batch")]
    pub cleanup_batch: u32,
}

fn default_project_batches() -> u32 {
    120
}
fn default_ip_batches() -> u32 {
    120
}
fn default_cleanup_batch() -> u32 {
    1000
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            project_batches_per_minute: default_project_batches(),
            ip_batches_per_minute: default_ip_batches(),
            cleanup_batch: default_cleanup_batch(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
    #[serde(default = "default_static_dir")]
    pub static_dir: PathBuf,
    pub admin: AdminConfig,
    #[serde(default = "default_retention_days")]
    pub retention_days: u32,
    #[serde(default)]
    pub limits: Limits,
    /// 是否信任 X-Forwarded-For 取来源 IP。仅在确认代理可信后开启。
    #[serde(default)]
    pub trust_proxy: bool,
    pub projects: Vec<ProjectConfig>,
}

fn default_listen() -> String {
    "127.0.0.1:8080".into()
}
fn default_data_dir() -> PathBuf {
    "./data".into()
}
fn default_static_dir() -> PathBuf {
    "./web/dist".into()
}
fn default_retention_days() -> u32 {
    7
}

impl Config {
    /// 读取 TOML 配置并应用环境变量覆盖：
    /// `LOGLOG_LISTEN`、`LOGLOG_DATA_DIR`、`LOGLOG_STATIC_DIR`、
    /// `LOGLOG_ADMIN_USERNAME`、`LOGLOG_ADMIN_PASSWORD`。
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("read config {}: {e}", path.display()))?;
        let mut config: Config = toml::from_str(&text).map_err(|e| format!("parse config: {e}"))?;
        if let Ok(v) = std::env::var("LOGLOG_LISTEN") {
            config.listen = v;
        }
        if let Ok(v) = std::env::var("LOGLOG_DATA_DIR") {
            config.data_dir = v.into();
        }
        if let Ok(v) = std::env::var("LOGLOG_STATIC_DIR") {
            config.static_dir = v.into();
        }
        if let Ok(v) = std::env::var("LOGLOG_ADMIN_USERNAME") {
            config.admin.username = v;
        }
        if let Ok(v) = std::env::var("LOGLOG_ADMIN_PASSWORD") {
            config.admin.password = v;
        }
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.admin.username.is_empty() || self.admin.password.len() < 8 {
            return Err("admin.username 必填，admin.password 至少 8 字节".into());
        }
        if self.projects.is_empty() {
            return Err("至少配置一个项目".into());
        }
        if self.retention_days == 0 {
            return Err("retention_days 至少为 1".into());
        }
        if self.limits.cleanup_batch == 0 {
            return Err("limits.cleanup_batch 至少为 1".into());
        }
        let mut ids = HashSet::new();
        let mut keys = HashSet::new();
        for p in &self.projects {
            if p.id.is_empty()
                || p.id.len() > 64
                || !p
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err(format!("项目 id 非法: {:?}", p.id));
            }
            if !ids.insert(&p.id) {
                return Err(format!("项目 id 重复: {}", p.id));
            }
            if p.name.is_empty() {
                return Err(format!("项目 {} 缺少 name", p.id));
            }
            for key in p.web_write_key.iter().chain(p.rust_write_key.iter()) {
                if key.len() < 16 {
                    return Err(format!("项目 {} 的写入凭据至少 16 字节", p.id));
                }
                if !keys.insert(key) {
                    return Err("写入凭据在项目或平台间重复".into());
                }
            }
            for origin in &p.allowed_origins {
                let rest = origin
                    .strip_prefix("https://")
                    .or_else(|| origin.strip_prefix("http://"));
                match rest {
                    Some(rest)
                        if !rest.is_empty()
                            && !rest.contains('/')
                            && !rest.contains(char::is_whitespace) => {}
                    _ => return Err(format!("项目 {} 的 allowed_origins 必须是完整 Origin（scheme://host[:port]）: {origin:?}", p.id)),
                }
            }
            if p.web_write_key.is_some() && p.allowed_origins.is_empty() {
                return Err(format!(
                    "项目 {} 配置了 Web 凭据但没有 allowed_origins",
                    p.id
                ));
            }
        }
        Ok(())
    }

    /// (凭据, 项目下标, 平台) 列表，鉴权时逐项常量时间比较。
    pub fn key_index(&self) -> Vec<(String, usize, Platform)> {
        let mut out = Vec::new();
        for (i, p) in self.projects.iter().enumerate() {
            if let Some(k) = &p.web_write_key {
                out.push((k.clone(), i, Platform::Web));
            }
            if let Some(k) = &p.rust_write_key {
                out.push((k.clone(), i, Platform::Rust));
            }
        }
        out
    }

    /// 所有项目允许来源的并集，用于预检。
    pub fn origin_union(&self) -> HashSet<String> {
        self.projects
            .iter()
            .flat_map(|p| p.allowed_origins.iter().cloned())
            .collect()
    }
}
