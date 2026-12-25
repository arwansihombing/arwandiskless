use crate::models::{ClientRecord, DriverInfEntry, LogEntry, MasterImageMeta, ServiceSnapshot};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ComponentKind {
    Dhcp,
    Tftp,
    HttpBoot,
    Iscsi,
}

impl ComponentKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            ComponentKind::Dhcp => "DHCP Server (UDP 67)",
            ComponentKind::Tftp => "TFTP Server (UDP 69)",
            ComponentKind::HttpBoot => "HTTP/iPXE Boot Server",
            ComponentKind::Iscsi => "iSCSI Target (TCP 3260)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcCommand {
    Ping,
    GetDashboard,
    ListClients,
    ListImages,
    ListDrivers,
    GetRecentLogs { limit: usize },
    StartComponent(ComponentKind),
    StopComponent(ComponentKind),
    RestartComponent(ComponentKind),
    SetActiveImage { file_name: String },
    RegisterPublishedImage(MasterImageMeta),
    ResetClientWriteback { mac_address: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcEnvelope {
    pub auth_token: String,
    pub command: IpcCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcResponse {
    Pong { server_version: String },
    Dashboard(ServiceSnapshot),
    Clients(Vec<ClientRecord>),
    Images(Vec<MasterImageMeta>),
    Drivers(Vec<DriverInfEntry>),
    Logs(Vec<LogEntry>),
    Ack { message: String },
    Error { code: u16, message: String },
}
