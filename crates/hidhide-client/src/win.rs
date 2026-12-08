//! The Win32 side: the control device, our own NT image path, and device
//! instance IDs. Every `unsafe` block says why it is sound.

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::ptr;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_Interface_PropertyW, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROP_TYPE_STRING};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_BUSY, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER,
    ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA, ERROR_NOT_SUPPORTED,
    ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_NAME_NORMALIZED, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetFinalPathNameByHandleW, OPEN_EXISTING, VOLUME_NAME_NT,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::Error;
use crate::contract::{
    IOCTL_ADD_SESSION_BLACKLIST, IOCTL_CLR_SESSION_BLACKLIST, IOCTL_GET_ACTIVE,
    IOCTL_GET_BLACKLIST, IOCTL_GET_WHITELIST, IOCTL_SET_BLACKLIST, IOCTL_SET_WHITELIST,
    decode_multi_sz, encode_multi_sz,
};

/// The control device's DOS name (`HidHide` API documentation).
const CONTROL_PATH: &str = r"\\.\HidHide";
/// First buffer size for reading a list; grown when the driver asks for more.
const FIRST_LIST_BUFFER: usize = 4096;
/// Upper bound for a list buffer, as a guard against a runaway size.
const MAX_LIST_BUFFER: usize = 4 * 1024 * 1024;

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

fn os_code(err: &io::Error) -> Option<u32> {
    err.raw_os_error().and_then(|c| u32::try_from(c).ok())
}

/// An open handle to `\\.\HidHide`. The device accepts one client at a time,
/// so open it for one task and drop it right away.
#[derive(Debug)]
pub struct Control {
    handle: HANDLE,
}

impl Control {
    /// Opens the control device.
    ///
    /// # Errors
    ///
    /// [`Error::NotInstalled`] when the driver is missing, [`Error::Busy`] when
    /// another program holds the device or access is refused.
    pub fn open() -> Result<Self, Error> {
        let path = wide(OsStr::new(CONTROL_PATH));
        // SAFETY: `path` is NUL-terminated and outlives the call; null security
        // attributes and a null template handle are documented as allowed.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let err = io::Error::last_os_error();
            return Err(match os_code(&err) {
                Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => Error::NotInstalled,
                Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_BUSY) => Error::Busy,
                _ => Error::Io(err),
            });
        }
        Ok(Self { handle })
    }

    /// One synchronous request. Returns the bytes written to `output`.
    fn ioctl(&self, code: u32, input: &[u8], output: &mut [u8]) -> io::Result<usize> {
        let in_len = u32::try_from(input.len()).map_err(io::Error::other)?;
        let out_len = u32::try_from(output.len()).map_err(io::Error::other)?;
        let mut returned = 0u32;
        let in_ptr = if input.is_empty() {
            ptr::null()
        } else {
            input.as_ptr().cast()
        };
        let out_ptr = if output.is_empty() {
            ptr::null_mut()
        } else {
            output.as_mut_ptr().cast()
        };
        // SAFETY: `self.handle` is an open handle owned by this value. The input
        // and output pointers are either null with length 0 or point to live
        // buffers of exactly the given lengths. No OVERLAPPED: the call is synchronous.
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                code,
                in_ptr,
                in_len,
                out_ptr,
                out_len,
                &raw mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(returned as usize)
    }

    fn get_list(&self, code: u32) -> Result<Vec<String>, Error> {
        let mut size = FIRST_LIST_BUFFER;
        loop {
            let mut buf = vec![0u8; size];
            match self.ioctl(code, &[], &mut buf) {
                Ok(n) if n <= size => return Ok(decode_multi_sz(&buf[..n])),
                // The driver reports the size it needs.
                Ok(n) if n <= MAX_LIST_BUFFER => size = n,
                Err(err)
                    if matches!(
                        os_code(&err),
                        Some(ERROR_MORE_DATA | ERROR_INSUFFICIENT_BUFFER)
                    ) && size < MAX_LIST_BUFFER =>
                {
                    size *= 4;
                }
                Ok(_) => return Err(Error::Io(io::Error::other("HidHide list is too large"))),
                Err(err) => return Err(Error::Io(err)),
            }
        }
    }

    fn set_list(&self, code: u32, items: &[String]) -> Result<(), Error> {
        self.ioctl(code, &encode_multi_sz(items), &mut [])?;
        Ok(())
    }

    /// Programs that still see hidden devices (NT image paths).
    ///
    /// # Errors
    ///
    /// When the request fails.
    pub fn whitelist(&self) -> Result<Vec<String>, Error> {
        self.get_list(IOCTL_GET_WHITELIST)
    }

    /// Replaces the whitelist.
    ///
    /// # Errors
    ///
    /// When the request fails.
    pub fn set_whitelist(&self, items: &[String]) -> Result<(), Error> {
        self.set_list(IOCTL_SET_WHITELIST, items)
    }

    /// The persistent blacklist (device instance IDs).
    ///
    /// # Errors
    ///
    /// When the request fails.
    pub fn blacklist(&self) -> Result<Vec<String>, Error> {
        self.get_list(IOCTL_GET_BLACKLIST)
    }

    /// Replaces the persistent blacklist.
    ///
    /// # Errors
    ///
    /// When the request fails.
    pub fn set_blacklist(&self, items: &[String]) -> Result<(), Error> {
        self.set_list(IOCTL_SET_BLACKLIST, items)
    }

    /// True when device hiding is switched on globally.
    ///
    /// # Errors
    ///
    /// When the request fails.
    pub fn active(&self) -> Result<bool, Error> {
        let mut byte = [0u8; 1];
        let n = self.ioctl(IOCTL_GET_ACTIVE, &[], &mut byte)?;
        Ok(n == 1 && byte[0] != 0)
    }

    /// Hides devices until this process ends (the driver drops the entries itself).
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] when the driver predates the session blacklist.
    pub fn add_session(&self, ids: &[String]) -> Result<(), Error> {
        match self.ioctl(IOCTL_ADD_SESSION_BLACKLIST, &encode_multi_sz(ids), &mut []) {
            Ok(_) => Ok(()),
            // Older drivers answer unknown codes with STATUS_INVALID_PARAMETER.
            Err(err)
                if matches!(
                    os_code(&err),
                    Some(ERROR_INVALID_PARAMETER | ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED)
                ) =>
            {
                Err(Error::Unsupported)
            }
            Err(err) => Err(Error::Io(err)),
        }
    }

    /// Removes this process's session entries.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] on drivers without the session blacklist.
    pub fn clear_session(&self) -> Result<(), Error> {
        match self.ioctl(IOCTL_CLR_SESSION_BLACKLIST, &[], &mut []) {
            Ok(_) => Ok(()),
            Err(err)
                if matches!(
                    os_code(&err),
                    Some(ERROR_INVALID_PARAMETER | ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED)
                ) =>
            {
                Err(Error::Unsupported)
            }
            Err(err) => Err(Error::Io(err)),
        }
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        // SAFETY: `handle` is valid and owned by this value; it is closed once, here.
        unsafe { CloseHandle(self.handle) };
    }
}

/// This program's path in the NT form the whitelist stores, for example
/// `\Device\HarddiskVolume3\Program Files\DS4Tray\ds4tray.exe`.
///
/// # Errors
///
/// When the executable cannot be opened or its path not resolved.
pub fn own_image_path() -> io::Result<String> {
    let exe = std::env::current_exe()?;
    let file = File::open(&exe)?;
    let handle: HANDLE = file.as_raw_handle();
    let mut buf = vec![0u16; 512];
    loop {
        let len = u32::try_from(buf.len()).map_err(io::Error::other)?;
        // SAFETY: `handle` belongs to `file`, which stays open for the call;
        // `buf` holds `len` writable UTF-16 units.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                handle,
                buf.as_mut_ptr(),
                len,
                FILE_NAME_NORMALIZED | VOLUME_NAME_NT,
            )
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        // A return value larger than the buffer is the size needed, NUL included.
        if n >= buf.len() {
            buf.resize(n + 1, 0);
            continue;
        }
        return Ok(String::from_utf16_lossy(&buf[..n]));
    }
}

/// The device instance ID (for example `HID\VID_054C&PID_09CC&MI_03\7&...`)
/// behind a HID device interface path as `hidapi` reports it. The result
/// identifies the user's hardware: do not log it.
///
/// # Errors
///
/// When Windows cannot resolve the interface.
pub fn instance_id_from_interface(interface_path: &str) -> io::Result<String> {
    let path = wide(OsStr::new(interface_path));
    // A `const` in windows-sys: copy it to a local so it has an address.
    let key = DEVPKEY_Device_InstanceId;
    let mut prop_type = 0u32;
    let mut size = 0u32;
    // SAFETY: `path` is NUL-terminated; a null buffer with size 0 asks for the
    // needed size, which Windows writes to `size`.
    let cr = unsafe {
        CM_Get_Device_Interface_PropertyW(
            path.as_ptr(),
            &raw const key,
            &raw mut prop_type,
            ptr::null_mut(),
            &raw mut size,
            0,
        )
    };
    if cr != CR_BUFFER_SMALL && cr != CR_SUCCESS {
        return Err(io::Error::other(format!(
            "CM_Get_Device_Interface_PropertyW failed: {cr}"
        )));
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: as above; `buf` holds exactly `size` writable bytes.
    let cr = unsafe {
        CM_Get_Device_Interface_PropertyW(
            path.as_ptr(),
            &raw const key,
            &raw mut prop_type,
            buf.as_mut_ptr(),
            &raw mut size,
            0,
        )
    };
    if cr != CR_SUCCESS || prop_type != DEVPROP_TYPE_STRING {
        return Err(io::Error::other(format!(
            "CM_Get_Device_Interface_PropertyW failed: {cr} (type {prop_type})"
        )));
    }
    let units: Vec<u16> = buf
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .take_while(|u| *u != 0)
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_path_is_in_nt_form() {
        let path = own_image_path().unwrap();
        assert!(path.starts_with(r"\Device\"), "{path}");
        assert!(path.to_lowercase().ends_with(".exe"), "{path}");
    }

    #[test]
    fn a_bogus_interface_has_no_instance_id() {
        assert!(
            instance_id_from_interface(r"\\?\hid#nothing#{00000000-0000-0000-0000-000000000000}")
                .is_err()
        );
    }
}
