use std::future::Future;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::runtime::{Handle, Runtime};

/// 全局精简 Tokio 运行时：限制为 2 个工作线程以压低空闲内存与线程开销
static TOKIO_RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("zzjun4ai-io")
        .thread_keep_alive(Duration::from_secs(15))
        .enable_all()
        .build()
        .expect("无法初始化 Tokio 后台运行时")
});

/// 显式预热运行时（在 main 启动早期调用一次）
pub fn init_tokio_bridge() -> Handle {
    TOKIO_RUNTIME.handle().clone()
}

/// 将依赖 Tokio reactor 的异步 Future 派发到后台线程执行
pub fn spawn_tokio<F, T>(future: F) -> tokio::task::JoinHandle<T>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    TOKIO_RUNTIME.spawn(future)
}
