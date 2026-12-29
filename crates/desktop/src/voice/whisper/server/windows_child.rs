//! Put the server in the job at creation. The bar can die even before spawn returns.
use std::{ffi::c_void, mem::size_of, os::windows::{ffi::OsStrExt,io::{AsRawHandle,FromRawHandle,OwnedHandle}}, process::Command};
use windows::{core::{PCWSTR,PWSTR},Win32::{Foundation::{HANDLE,WAIT_TIMEOUT},System::Threading::*}};

pub(super) struct Child {
    _job: OwnedHandle,
    process: OwnedHandle,
}

fn kill_on_close() -> Option<OwnedHandle> {
    use windows::Win32::System::JobObjects::*;
    unsafe {
        let handle = CreateJobObjectW(None,None).ok()?;
        let job = OwnedHandle::from_raw_handle(handle.0);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(handle,JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),std::mem::size_of_val(&limits) as u32).ok()?;
        Some(job)
    }
}

// Only fixed switches and Windows file names go here. None can end in a slash or contain a quote.
impl Child {
    pub(super) fn start(cmd: &Command) -> Option<Self> {
        let job = kill_on_close()?;
        let mut line = Vec::new();
        for word in std::iter::once(cmd.get_program()).chain(cmd.get_args()) {
            if !line.is_empty() { line.push(32); }
            line.push(34);
            for c in word.encode_wide() {
                if c == 0 || c == 34 { return None; }
                line.push(c);
            }
            if line.last() == Some(&92) { return None; }
            line.push(34);
        }
        line.push(0);
        let mut info = PROCESS_INFORMATION::default();
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        unsafe {
            let mut size = 0;
            let _ = InitializeProcThreadAttributeList(None,1,None,&mut size);
            let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(list),1,None,&mut size).ok()?;
            startup.lpAttributeList = list;
            let handle = job.as_raw_handle();
            let result = UpdateProcThreadAttribute(list,0,PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
                Some(std::ptr::from_ref(&handle).cast::<c_void>()),size_of::<HANDLE>(),None,None)
                .and_then(|_| CreateProcessW(PCWSTR::null(),Some(PWSTR(line.as_mut_ptr())),None,None,false,
                    CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,None,PCWSTR::null(),&startup.StartupInfo,&mut info));
            DeleteProcThreadAttributeList(list);
            result.ok()?;
            drop(OwnedHandle::from_raw_handle(info.hThread.0));
            Some(Self { _job:job, process:OwnedHandle::from_raw_handle(info.hProcess.0) })
        }
    }

    pub(super) fn running(&self) -> bool {
        unsafe { WaitForSingleObject(HANDLE(self.process.as_raw_handle()),0) == WAIT_TIMEOUT }
    }
}
