//! Roblox Place ID launching.
//!
//! This command validates the requested Place ID, performs fresh installation detection,
//! and asks Windows to activate the registered Roblox URL protocol.
//!
//! An accepted request is not proof that Roblox started or entered the experience.

use serde::Serialize;
use ts_rs::TS;

use crate::error::AppError;
use crate::launcher::roblox::{DetectionStatus, detect};
use crate::platform::roblox::SystemEnvironment;
use crate::platform::roblox_launch;

/// The outcome of a Roblox launch request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LaunchStatus {
    /// Windows accepted the protocol activation request.
    Accepted,
    /// Detection confirmed that no supported Roblox installation was found.
    NotDetected,
    /// Detection could not confirm whether Roblox is installed.
    Inconclusive,
    /// This operating system does not support the operation.
    Unsupported,
    /// Windows rejected the protocol activation request.
    Failed,
}

/// Information returned after a launch request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RobloxLaunchResult {
    pub status: LaunchStatus,
    pub place_id: String,
    pub message: String,
}

/// Accepts only a positive decimal Place ID that fits in an unsigned 64-bit integer.
///
/// Leading zeroes are removed from the returned canonical value.
fn validate_place_id(value: &str) -> Result<String, &'static str> {
    if value.is_empty() || value.len() > 20 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Place ID must contain only decimal digits.");
    }

    let number = value
        .parse::<u64>()
        .map_err(|_| "Place ID is outside the supported numeric range.")?;

    if number == 0 {
        return Err("Place ID must be greater than zero.");
    }

    Ok(number.to_string())
}

fn result(
    status: LaunchStatus,
    place_id: String,
    message: impl Into<String>,
) -> RobloxLaunchResult {
    RobloxLaunchResult {
        status,
        place_id,
        message: message.into(),
    }
}

/// Launches a Roblox experience using its Place ID.
///
/// This command does not guarantee that Roblox successfully starts or enters the experience.
#[tauri::command]
pub async fn launch_roblox_place(place_id: String) -> Result<RobloxLaunchResult, AppError> {
    let place_id =
        validate_place_id(&place_id).map_err(|message| AppError::Invalid(message.into()))?;

    tauri::async_runtime::spawn_blocking(move || {
        let detection = detect(&SystemEnvironment);

        match detection.status {
            DetectionStatus::Unsupported => Ok(result(
                LaunchStatus::Unsupported,
                place_id,
                "Roblox launching is supported only on Windows.",
            )),

            DetectionStatus::NotDetected => Ok(result(
                LaunchStatus::NotDetected,
                place_id,
                "No supported Roblox installation was detected.",
            )),

            DetectionStatus::Inconclusive => Ok(result(
                LaunchStatus::Inconclusive,
                place_id,
                "Roblox installation could not be confirmed. Check the installation and try again.",
            )),

            DetectionStatus::Detected => {
                match roblox_launch::launch_place(&place_id) {
                    Ok(()) => Ok(result(
                        LaunchStatus::Accepted,
                        place_id,
                        "Windows accepted the Roblox launch request. Game entry has not been verified.",
                    )),

                    Err(error) => {
                        eprintln!("[launcher] Roblox protocol activation failed: {error}");

                        Ok(result(
                            LaunchStatus::Failed,
                            place_id,
                            "Windows could not open the Roblox launch request. Check your Roblox installation and protocol handler.",
                        ))
                    }
                }
            }
        }
    })
    .await
    .map_err(|error| {
        eprintln!("[launcher] Roblox launch task failed: {error}");
        AppError::Internal
    })?
}

#[cfg(test)]
mod tests {
    use super::validate_place_id;

    #[test]
    fn accepts_positive_place_ids() {
        assert_eq!(validate_place_id("123456789"), Ok("123456789".into()));
        assert_eq!(validate_place_id("00042"), Ok("42".into()));
    }

    #[test]
    fn rejects_zero() {
        assert!(validate_place_id("0").is_err());
    }

    #[test]
    fn rejects_empty_input() {
        assert!(validate_place_id("").is_err());
    }

    #[test]
    fn rejects_non_decimal_input() {
        assert!(validate_place_id("-123").is_err());
        assert!(validate_place_id("12.3").is_err());
        assert!(validate_place_id("1e5").is_err());
        assert!(validate_place_id("123abc").is_err());
        assert!(validate_place_id(" 123 ").is_err());
    }

    #[test]
    fn rejects_values_outside_u64_range() {
        assert!(validate_place_id("18446744073709551616").is_err());
    }

    #[test]
    fn rejects_excessively_long_input() {
        assert!(validate_place_id("123456789012345678901").is_err());
    }
}
