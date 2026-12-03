//! Explicit module registry and bounded local process protocol.
//! Callers serialize open/list/link/unlink using their process-shared state lock.
//! Invocation runs without that state lock and never retries.
mod protocol;
mod registry;
mod runner;

pub use protocol::Uncertain;
pub use registry::Registry;
