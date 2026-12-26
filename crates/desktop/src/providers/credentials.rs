use super::decode_key;
pub(super) use store::{exists, read, save};

#[cfg(target_os = "macos")]
mod store {
    use core_foundation::{
        base::{CFType, CFTypeRef, TCFType},
        boolean::CFBoolean,
        data::CFData,
        dictionary::{CFDictionary, CFDictionaryRef},
        string::{CFString, CFStringRef},
    };
    use std::ptr;

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        static kSecClass: CFStringRef;
        static kSecClassGenericPassword: CFStringRef;
        static kSecAttrService: CFStringRef;
        static kSecAttrAccount: CFStringRef;
        static kSecValueData: CFStringRef;
        static kSecReturnData: CFStringRef;
        static kSecReturnAttributes: CFStringRef;
        fn SecItemAdd(attrs: CFDictionaryRef, result: *mut CFTypeRef) -> i32;
        fn SecItemUpdate(query: CFDictionaryRef, attrs: CFDictionaryRef) -> i32;
        fn SecItemCopyMatching(query: CFDictionaryRef, result: *mut CFTypeRef) -> i32;
    }

    fn query(provider: &str) -> Vec<(CFString, CFType)> {
        // Security exports borrowed constants. Retain them for the dictionary.
        unsafe {
            vec![
                (CFString::wrap_under_get_rule(kSecClass), CFType::wrap_under_get_rule(kSecClassGenericPassword.cast())),
                (CFString::wrap_under_get_rule(kSecAttrService), CFString::new("Openfall").as_CFType()),
                (CFString::wrap_under_get_rule(kSecAttrAccount), CFString::new(provider).as_CFType()),
            ]
        }
    }

    pub fn save(provider: &str, key: &str) -> bool {
        const DUPLICATE_ITEM: i32 = -25299;
        let mut attrs = query(provider);
        unsafe {
            attrs.push((CFString::wrap_under_get_rule(kSecValueData), CFData::from_buffer(key.as_bytes()).as_CFType()));
            let item = CFDictionary::from_CFType_pairs(&attrs);
            match SecItemAdd(item.as_concrete_TypeRef(), ptr::null_mut()) {
                0 => true,
                DUPLICATE_ITEM => {
                    let (identity, data) = attrs.split_at(attrs.len() - 1);
                    let filter = CFDictionary::from_CFType_pairs(identity);
                    let changes = CFDictionary::from_CFType_pairs(data);
                    SecItemUpdate(filter.as_concrete_TypeRef(), changes.as_concrete_TypeRef()) == 0
                }
                _ => false,
            }
        }
    }

    /// Item attributes only: macOS answers this without unlocking the secret, so it never prompts.
    pub fn exists(provider: &str) -> bool {
        let mut attrs = query(provider);
        unsafe {
            attrs.push((CFString::wrap_under_get_rule(kSecReturnAttributes), CFBoolean::true_value().as_CFType()));
            let filter = CFDictionary::from_CFType_pairs(&attrs);
            let mut result = ptr::null();
            let found = SecItemCopyMatching(filter.as_concrete_TypeRef(), &mut result) == 0 && !result.is_null();
            if !result.is_null() {
                drop(CFType::wrap_under_create_rule(result));
            }
            found
        }
    }

    pub fn read(provider: &str) -> Option<String> {
        let mut attrs = query(provider);
        unsafe {
            attrs.push((CFString::wrap_under_get_rule(kSecReturnData), CFBoolean::true_value().as_CFType()));
            let filter = CFDictionary::from_CFType_pairs(&attrs);
            let mut result = ptr::null();
            let status = SecItemCopyMatching(filter.as_concrete_TypeRef(), &mut result);
            if status != 0 || result.is_null() {
                if std::env::var_os("OPENFALL_TRACE").is_some() {
                    eprintln!("keychain read for {provider}: status {status}");
                }
                return None;
            }
            // A single data-only match returns an owned CFData.
            let data = CFData::wrap_under_create_rule(result.cast());
            super::decode_key(data.bytes())
        }
    }
}

#[cfg(windows)]
mod store {
    use std::{ffi::c_void, ptr, slice};

    const GENERIC: u32 = 1;
    const PERSIST_LOCAL_MACHINE: u32 = 2;

    #[repr(C)]
    struct Credential {
        flags: u32,
        kind: u32,
        target: *mut u16,
        comment: *mut u16,
        last_written: [u32; 2],
        blob_size: u32,
        blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        username: *mut u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn CredWriteW(credential: *const Credential, flags: u32) -> i32;
        fn CredReadW(target: *const u16, kind: u32, flags: u32, result: *mut *mut Credential) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    fn target(provider: &str) -> Vec<u16> {
        format!("Openfall/{provider}").encode_utf16().chain([0]).collect()
    }

    pub fn save(provider: &str, key: &str) -> bool {
        let mut name = target(provider);
        // All optional pointers and reserved fields default to null or zero.
        let mut item: Credential = unsafe { std::mem::zeroed() };
        item.kind = GENERIC;
        item.target = name.as_mut_ptr();
        item.blob_size = key.len() as u32;
        item.blob = key.as_ptr().cast_mut();
        item.persist = PERSIST_LOCAL_MACHINE;
        unsafe { CredWriteW(&item, 0) != 0 }
    }

    pub fn exists(provider: &str) -> bool {
        read(provider).is_some()
    }

    pub fn read(provider: &str) -> Option<String> {
        let mut result = ptr::null_mut();
        unsafe {
            if CredReadW(target(provider).as_ptr(), GENERIC, 0, &mut result) == 0 || result.is_null() {
                return None;
            }
            let item = &*result;
            let key = if item.blob.is_null() {
                None
            } else {
                super::decode_key(slice::from_raw_parts(item.blob, item.blob_size as usize))
            };
            CredFree(result.cast());
            key
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod store {
    use std::{io::Write, process::{Command, Stdio}};

    fn tool(provider: &str, action: &str) -> Command {
        let mut cmd = Command::new("secret-tool");
        cmd.arg(action);
        if action == "store" {
            cmd.arg(format!("--label=Openfall {provider}"));
        }
        cmd.args(["service", "Openfall", "account", provider]).stderr(Stdio::null());
        cmd
    }

    pub fn save(provider: &str, key: &str) -> bool {
        let Ok(mut child) = tool(provider, "store").stdin(Stdio::piped()).stdout(Stdio::null()).spawn() else {
            return false;
        };
        // Close stdin before waiting so secret-tool sees EOF.
        let written = child.stdin.take().is_some_and(|mut input| input.write_all(key.as_bytes()).is_ok());
        child.wait().is_ok_and(|status| status.success()) && written
    }

    pub fn exists(provider: &str) -> bool {
        read(provider).is_some()
    }

    pub fn read(provider: &str) -> Option<String> {
        let output = tool(provider, "lookup").output().ok()?;
        if !output.status.success() {
            return None;
        }
        super::decode_key(&output.stdout)
    }
}
