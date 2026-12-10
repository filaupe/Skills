use crate::scope;
use std::{
    ffi::{c_void, OsString},
    fs::{File, OpenOptions},
    mem::{size_of, size_of_val},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null_mut, NonNull},
};

const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const SHARE_READ: u32 = 0x0001;
const SHARE_WRITE: u32 = 0x0002;
const ERROR: &str = "MCP link policy requires private Windows ownership and permissions";
type Ptr = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> Ptr;
    fn GetFileInformationByHandleEx(handle: Ptr, class: u32, info: Ptr, size: u32) -> i32;
    fn GetFinalPathNameByHandleW(handle: Ptr, name: *mut u16, length: u32, flags: u32) -> u32;
    fn LocalFree(memory: Ptr) -> Ptr;
    fn lstrlenW(text: *const u16) -> i32;
    fn CreateDirectoryW(path: *const u16, attributes: *mut SecurityAttributes) -> i32;
    fn GetLastError() -> u32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: Ptr, access: u32, token: *mut Ptr) -> i32;
    fn GetTokenInformation(token: Ptr, class: u32, info: Ptr, size: u32, needed: *mut u32) -> i32;
    fn GetSecurityInfo(
        handle: Ptr,
        kind: u32,
        flags: u32,
        owner: *mut Ptr,
        group: *mut Ptr,
        dacl: *mut Ptr,
        sacl: *mut Ptr,
        descriptor: *mut Ptr,
    ) -> u32;
    fn GetAclInformation(acl: Ptr, information: *mut AclSize, length: u32, class: u32) -> i32;
    fn GetAce(acl: Ptr, index: u32, ace: *mut Ptr) -> i32;
    fn EqualSid(left: Ptr, right: Ptr) -> i32;
    fn ConvertSidToStringSidW(sid: Ptr, text: *mut *mut u16) -> i32;
    fn IsWellKnownSid(sid: Ptr, kind: u32) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        revision: u32,
        descriptor: *mut Ptr,
        size: *mut u32,
    ) -> i32;
}

#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: Ptr,
    inherit_handle: i32,
}

#[repr(C)]
#[derive(Default)]
struct AclSize {
    count: u32,
    used: u32,
    free: u32,
}

#[repr(C)]
struct AceHeader {
    kind: u8,
    flags: u8,
    size: u16,
}

#[repr(C)]
struct AccessAce {
    header: AceHeader,
    mask: u32,
    sid_start: u32,
}

#[repr(C)]
#[derive(Default)]
struct FileStandardInfo {
    allocation_size: i64,
    end_of_file: i64,
    number_of_links: u32,
    delete_pending: u8,
    directory: u8,
}

struct LocalAllocation(NonNull<c_void>);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // Win32 allocates both SID strings and security descriptors with LocalAlloc.
        unsafe { LocalFree(self.0.as_ptr()) };
    }
}

// Protected DACL: owner, SYSTEM and Administrators; children inherit it.
pub(crate) fn create_private_directory(path: &Path) -> Result<(), String> {
    create_directory(path, "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")
}

// OWNER RIGHTS tracks the owner of each new object. A different default
// token owner can otherwise lock the same account out of its own cache.
pub(crate) fn create_private_cache_directory(path: &Path) -> Result<(), String> {
    let sid = with_current_user(|user| {
        let mut text = null_mut();
        // Windows returns a NUL-terminated string allocated by LocalAlloc.
        unsafe {
            if ConvertSidToStringSidW(user, &mut text) == 0 {
                return Err(ERROR.into());
            }
            let _allocation = LocalAllocation(NonNull::new(text.cast()).ok_or(ERROR)?);
            let length = lstrlenW(text);
            if length <= 0 {
                return Err(ERROR.into());
            }
            String::from_utf16(std::slice::from_raw_parts(text, length as usize))
                .map_err(|_| ERROR.into())
        }
    })?;
    let acl = format!("O:{sid}D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
    create_directory(path, &acl)
}

fn create_directory(path: &Path, acl: &str) -> Result<(), String> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let sddl: Vec<u16> = acl.encode_utf16().chain([0]).collect();
    let mut raw = null_mut();
    // The descriptor is allocated by the Win32 API and freed by LocalAllocation.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut raw,
            null_mut(),
        ) == 0
        {
            return Err(ERROR.into());
        }
        let descriptor = LocalAllocation(NonNull::new(raw).ok_or(ERROR)?);
        let mut attributes = SecurityAttributes {
            length: size_of::<SecurityAttributes>() as u32,
            descriptor: descriptor.0.as_ptr(),
            inherit_handle: 0,
        };
        if CreateDirectoryW(name.as_ptr(), &mut attributes) == 0 && GetLastError() != 183 {
            return Err(ERROR.into());
        }
    }
    Ok(())
}

pub(crate) fn restrict_policy_file_open(options: &mut OpenOptions) {
    options
        .custom_flags(OPEN_REPARSE_POINT)
        .share_mode(SHARE_READ);
}

pub(crate) fn cache_file_open(options: &mut OpenOptions) {
    options
        .custom_flags(OPEN_REPARSE_POINT)
        .share_mode(SHARE_READ | SHARE_WRITE);
}

pub(crate) fn open_directory(path: &Path) -> Result<(File, PathBuf), String> {
    inspect_directory(directory_handle(path).map_err(|_| ERROR)?)
}

pub(crate) fn check_cache_directory(path: &Path) -> Result<(), String> {
    let handle = directory_handle(path).map_err(|e| format!("cannot open cache directory: {e}"))?;
    inspect_directory(handle)
        .map(|_| ())
        .map_err(|_| "cannot verify private permissions on cache directory".into())
}

fn directory_handle(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
        .share_mode(SHARE_READ | SHARE_WRITE)
        .open(path)
}

fn inspect_directory(handle: File) -> Result<(File, PathBuf), String> {
    let metadata = handle.metadata().map_err(|_| ERROR)?;
    if !metadata.is_dir() || scope::unsafe_metadata(&metadata) {
        return Err(ERROR.into());
    }
    check_acl(&handle)?;
    let real = final_path(&handle)?;
    Ok((handle, real))
}

pub(crate) fn check_file(file: &File, expected: &Path) -> Result<(), String> {
    if final_path(file)? != expected {
        return Err("MCP link policy file redirected during inspection".into());
    }
    let mut info = FileStandardInfo::default();
    // FileStandardInfo is filled from the already-open handle.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            1,
            (&raw mut info).cast(),
            size_of::<FileStandardInfo>() as u32,
        )
    } == 0
        || info.number_of_links != 1
    {
        return Err(ERROR.into());
    }
    check_acl(file)
}

fn final_path(handle: &File) -> Result<PathBuf, String> {
    let raw = handle.as_raw_handle();
    // The first call obtains the buffer length, including the terminator.
    let length = unsafe { GetFinalPathNameByHandleW(raw, null_mut(), 0, 0) };
    if length == 0 || length > 32_768 {
        return Err(ERROR.into());
    }
    let mut name = vec![0; length as usize];
    // The buffer contains `length` writable UTF-16 code units.
    let used = unsafe { GetFinalPathNameByHandleW(raw, name.as_mut_ptr(), length, 0) };
    if used == 0 || used >= length {
        return Err(ERROR.into());
    }
    Ok(PathBuf::from(OsString::from_wide(&name[..used as usize])))
}

fn with_current_user<T>(use_sid: impl FnOnce(Ptr) -> Result<T, String>) -> Result<T, String> {
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER: u32 = 1;
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(ERROR.into());
        }
        let token = OwnedHandle::from_raw_handle(token);
        // TOKEN_USER begins with a SID pointer. This aligned buffer has room
        // for the header and the maximum SID length on 32-bit and 64-bit hosts.
        let mut token_info = [0usize; 32];
        let mut needed = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TOKEN_USER,
            token_info.as_mut_ptr().cast(),
            size_of_val(&token_info) as u32,
            &mut needed,
        ) == 0
        {
            return Err(ERROR.into());
        }
        let user = token_info[0] as Ptr;
        if user.is_null() {
            return Err(ERROR.into());
        }
        use_sid(user)
    }
}

fn check_acl(file: &File) -> Result<(), String> {
    const SE_FILE_OBJECT: u32 = 1;
    const OWNER_AND_DACL: u32 = 0x0005;
    const ACL_SIZE_INFORMATION: u32 = 2;
    const LOCAL_SYSTEM: u32 = 22;
    const BUILTIN_ADMINISTRATORS: u32 = 26;
    const OWNER_RIGHTS: u32 = 71;
    const INHERIT_ONLY: u8 = 0x08;

    // The token buffer and LocalAlloc descriptor keep all SID pointers alive.
    // GetAce returns entries inside the validated descriptor; only ordinary
    // allow ACEs are interpreted, with their Win32 size checked before use.
    with_current_user(|user| unsafe {
        let (mut raw, mut acl, mut owner) = (null_mut(), null_mut(), null_mut());
        let result = GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_AND_DACL,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut raw,
        );
        let _descriptor = NonNull::new(raw).map(LocalAllocation).ok_or(ERROR)?;
        let trusted = |sid: Ptr| {
            !sid.is_null()
                && (EqualSid(sid, user) != 0
                    || IsWellKnownSid(sid, LOCAL_SYSTEM) != 0
                    || IsWellKnownSid(sid, BUILTIN_ADMINISTRATORS) != 0)
        };
        let mut size = AclSize::default();
        if result != 0
            || acl.is_null()
            || !trusted(owner)
            || GetAclInformation(
                acl,
                &mut size,
                size_of::<AclSize>() as u32,
                ACL_SIZE_INFORMATION,
            ) == 0
        {
            return Err(ERROR.into());
        }
        for i in 0..size.count {
            let mut entry = null_mut();
            if GetAce(acl, i, &mut entry) == 0 || entry.is_null() {
                return Err(ERROR.into());
            }
            let header = &*entry.cast::<AceHeader>();
            if header.flags & INHERIT_ONLY != 0 || header.kind == 1 {
                continue; // Neither inherit-only entries nor deny ACEs grant access.
            }
            if header.kind != 0 || usize::from(header.size) < size_of::<AccessAce>() {
                return Err(ERROR.into());
            }
            let sid = (&raw mut (*entry.cast::<AccessAce>()).sid_start).cast();
            if !trusted(sid) && IsWellKnownSid(sid, OWNER_RIGHTS) == 0 {
                return Err(ERROR.into());
            }
        }
        Ok(())
    })
}
