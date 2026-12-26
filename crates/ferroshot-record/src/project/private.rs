//! Creates a file that only the current user can read. An existing file is an error.

use std::fs::File;
use std::io::Result;
use std::path::Path;

#[cfg(not(windows))]
pub fn create(path: &Path) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

#[cfg(windows)]
pub use access::create;

#[cfg(windows)]
mod access {
    use super::{File, Path, Result};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::Win32::Foundation::{GENERIC_WRITE, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows::Win32::Storage::FileSystem::{
        CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    /// Memory that a security function allocated with `LocalAlloc`.
    struct Local(*mut c_void);

    impl Drop for Local {
        fn drop(&mut self) {
            // SAFETY: the pointer came from `LocalAlloc` and is freed once.
            unsafe { LocalFree(Some(HLOCAL(self.0))) };
        }
    }

    /// The access list is protected, so nothing is inherited from the folder.
    pub fn create(path: &Path) -> Result<File> {
        let rules = HSTRING::from(format!("D:P(A;;FA;;;{})", current_user()?));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the text is a valid string and the out pointer is valid for the call.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &rules,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }?;
        let descriptor = Local(descriptor.0);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the name ends in a zero, and the attributes outlive the call.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(name.as_ptr()),
                GENERIC_WRITE.0,
                FILE_SHARE_READ,
                Some(&attributes),
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }?;
        // SAFETY: a new handle that nothing else owns.
        Ok(unsafe { File::from_raw_handle(handle.0) })
    }

    /// The security identifier of the user this process runs as, such as `S-1-5-21-...`.
    fn current_user() -> Result<String> {
        let mut token = HANDLE::default();
        // SAFETY: the pseudo handle of this process and a valid out pointer.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }?;
        // SAFETY: a new handle that nothing else owns.
        let _token = unsafe { OwnedHandle::from_raw_handle(token.0) };
        // Room for the structure and the longest identifier behind it, aligned for its pointer.
        let mut buffer = [0_u64; 32];
        let mut length = 0;
        // SAFETY: the buffer is as large as announced.
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                size_of_val(&buffer) as u32,
                &mut length,
            )
        }?;
        // SAFETY: the call above filled the buffer with this structure.
        let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
        let mut text = PWSTR::null();
        // SAFETY: the identifier lives in the buffer; the out pointer is valid.
        unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }?;
        let _text = Local(text.0.cast());
        // SAFETY: the call above returned a string that ends in a zero.
        Ok(unsafe { text.to_string() }.unwrap_or_default())
    }
}
