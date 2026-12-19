//! 前端薄 UI 编排层。
//!
//! 统一封装后台 Tokio 调度、多步领域服务调用、Toast 通知与全局状态更新，
//! 使 `src/ui/` 仅负责渲染与事件分发，不再直接触碰 `RUNTIME.spawn` 或拼接多步写操作。

pub mod ai;
pub mod attachment;
pub mod literature;
pub mod metadata;
pub mod settings;
pub mod subscription;

pub use ai::start_literature_summary;

use std::future::Future;

/// 在全局 Tokio Runtime 上派生异步任务并等待结果。
pub async fn run_async<F, T>(future: F) -> Result<T, tokio::task::JoinError>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    crate::RUNTIME.spawn(future).await
}

/// 在全局 Tokio Runtime 上派生后台异步任务（无需调用方等待结果）。
pub fn spawn_detached<F>(future: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    let _ = crate::RUNTIME.spawn(future);
}

/// 在全局 Tokio Runtime 阻塞线程池中执行同步领域操作并等待结果。
pub async fn run_blocking<F, T>(func: F) -> Result<T, tokio::task::JoinError>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    crate::RUNTIME.spawn_blocking(func).await
}
