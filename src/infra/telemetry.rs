use chrono::Local;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

static LOG_GUARD: OnceLock<WorkerGuard> = OnceLock::new();

/// 初始化按日滚动日志与未捕获 panic 崩溃报告钩子
pub fn init_telemetry(logs_dir: &Path) {
    let _ = fs::create_dir_all(logs_dir);
    prune_old_logs(logs_dir, 7);
    install_panic_hook(logs_dir.to_path_buf());

    let file_appender = tracing_appender::rolling::daily(logs_dir, "keybox.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let _ = LOG_GUARD.set(guard);

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(non_blocking)
        .try_init();
}

fn install_panic_hook(logs_dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ts = Local::now().format("%Y%m%d-%H%M%S");
        let path = logs_dir.join(format!("crash-{ts}.log"));
        let backtrace = std::backtrace::Backtrace::force_capture();
        let report = format!("KeyBox Crash Report ({ts})\n{info}\n\nBacktrace:\n{backtrace}\n");
        let _ = fs::write(&path, report);
        previous(info);
    }));
}

fn prune_old_logs(logs_dir: &Path, keep_days: u64) {
    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(keep_days * 24 * 60 * 60))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let Ok(entries) = fs::read_dir(logs_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_log = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("keybox.log") || n.starts_with("crash-"));
        if !is_log {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if let Ok(modified) = meta.modified() {
                if modified < cutoff {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
}
