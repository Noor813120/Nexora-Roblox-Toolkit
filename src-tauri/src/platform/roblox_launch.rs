//! Windows protocol activation for Roblox Place IDs.
//!
//! This module asks Windows to open a Roblox URL through its registered protocol handler.
//! It does not inject into, inspect, modify, or control a Roblox process.
//!
//! An accepted ShellExecuteW request does not prove that Roblox started or entered the game.

#[cfg(windows)]
pub fn launch_place(place_id: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let uri = format!("roblox://placeId={place_id}");

    let uri_wide: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();

    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::null(),
            PCWSTR(uri_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };

    // ShellExecuteW returns a value greater than 32 when the request is accepted.
    let result_code = result.0 as usize;

    if result_code <= 32 {
        return Err(format!(
            "Windows rejected the Roblox protocol request (code {result_code})."
        ));
    }

    Ok(())
}

/// This function exists on every platform so the command has a consistent interface.
#[cfg(not(windows))]
pub fn launch_place(_place_id: &str) -> Result<(), String> {
    Err("Roblox protocol launching is supported only on Windows.".into())
}
