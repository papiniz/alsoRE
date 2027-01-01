use anyhow::{bail, Result};
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

pub fn command_line(path: &str) -> String {
    let extension = Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "exe" | "scr" | "com" | "bin" => format!("\"{path}\""),
        "dll" => format!("rundll32.exe \"{path}\",#1"),
        "ps1" => format!("powershell.exe -ExecutionPolicy Bypass -File \"{path}\""),
        "bat" | "cmd" => format!("cmd.exe /c \"{path}\""),
        "vbs" | "vbe" | "js" | "jse" | "wsf" => format!("wscript.exe \"{path}\""),
        "hta" => format!("mshta.exe \"{path}\""),
        "msi" => format!("msiexec.exe /i \"{path}\""),
        _ => format!("cmd.exe /c start \"\" \"{path}\""),
    }
}

pub struct Child {
    pub pid: u32,
    thread: HANDLE,
    process: HANDLE,
}

impl Child {
    pub fn resume(self) {
        unsafe {
            ResumeThread(self.thread);
            CloseHandle(self.thread);
            CloseHandle(self.process);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn start(path: &str) -> Result<Child> {
    let mut command = wide(&command_line(path));
    let directory = wide(&Path::new(path).parent().map(|p| p.display().to_string()).unwrap_or_default());
    unsafe {
        let mut shell_pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut shell_pid);
        let mut shell = if shell_pid != 0 { OpenProcess(PROCESS_CREATE_PROCESS, 0, shell_pid) } else { std::ptr::null_mut() };

        let mut size = 0;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>()).max(1)];
        let list = buffer.as_mut_ptr().cast();
        let mut startup: STARTUPINFOEXW = std::mem::zeroed();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        let mut flags = CREATE_SUSPENDED | CREATE_NEW_CONSOLE;
        if !shell.is_null()
            && InitializeProcThreadAttributeList(list, 1, 0, &mut size) != 0
            && UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize, std::ptr::from_mut(&mut shell).cast(), size_of::<HANDLE>(), std::ptr::null_mut(), std::ptr::null()) != 0
        {
            startup.lpAttributeList = list;
            flags |= EXTENDED_STARTUPINFO_PRESENT;
        } else {
            startup.StartupInfo.cb = size_of::<STARTUPINFOW>() as u32;
        }
        let mut info: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessW(std::ptr::null(), command.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, flags, std::ptr::null(), directory.as_ptr(), &startup.StartupInfo, &mut info);
        let error = std::io::Error::last_os_error();
        if !shell.is_null() {
            CloseHandle(shell);
        }
        if ok == 0 {
            bail!("the file could not be started: {error}");
        }
        Ok(Child { pid: info.dwProcessId, thread: info.hThread, process: info.hProcess })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_each_kind_with_its_host() {
        assert_eq!(command_line(r"C:\a b\x.EXE"), "\"C:\\a b\\x.EXE\"");
        assert!(command_line("x.dll").starts_with("rundll32.exe"));
        assert!(command_line("x.js").starts_with("wscript.exe"));
        assert!(command_line("x.docm").starts_with("cmd.exe /c start"));
    }
}
