pub mod config;
pub mod models;
pub mod protocol;

pub use config::AppConfig;
pub use models::*;
pub use protocol::{ComponentKind, IpcCommand, IpcEnvelope, IpcResponse};
