use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpticalDrive {
    pub(crate) drive_letter: String,
    pub(crate) volume_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateIsoRequest {
    pub(crate) drive_letter: String,
    pub(crate) output_path: String,
    pub(crate) volume_label: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateIsoResult {
    pub(crate) output_path: String,
    pub(crate) bytes_written: u64,
    pub(crate) command_output: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IsoProgressEvent {
    pub(crate) operation: String,
    pub(crate) phase: String,
    pub(crate) processed: u64,
    pub(crate) total: Option<u64>,
    pub(crate) unit: String,
    pub(crate) percent: Option<f64>,
    pub(crate) message: String,
    pub(crate) speed_mib_s: Option<f64>,
}

#[derive(Debug, Default)]
pub(crate) struct IsoCancellationState {
    pub(crate) drive: Arc<AtomicBool>,
}
