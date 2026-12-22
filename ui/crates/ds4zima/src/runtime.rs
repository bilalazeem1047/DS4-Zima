//! The .NET 10 Desktop Runtime a framework-dependent core needs, looked up
//! the way the core's apphost will look for it.
#![cfg_attr(not(windows), allow(dead_code))]
use std::path::{Path, PathBuf};

/// Microsoft's permanent link to the newest 10.0 x64 Desktop Runtime setup.
pub const INSTALLER_URL: &str = "https://aka.ms/dotnet/10.0/windowsdesktop-runtime-win-x64.exe";

/// A self-contained core brings its own runtime.
pub fn is_self_contained(core_dir: &Path) -> bool {
    core_dir.join("Runtime").join("coreclr.dll").is_file() || core_dir.join("coreclr.dll").is_file()
}

/// Whether the dotnet folder holds a released 10.x of both shared frameworks.
pub fn has_desktop_runtime(dotnet: &Path) -> bool {
    ["Microsoft.NETCore.App", "Microsoft.WindowsDesktop.App"].iter().all(|name| {
        let Ok(versions) = std::fs::read_dir(dotnet.join("shared").join(name)) else {
            return false;
        };
        versions.flatten().any(|v| {
            let version = v.file_name().to_string_lossy().into_owned();
            // a preview cannot satisfy 10.0.0, and an uninstall can leave an empty folder
            version.starts_with("10.") && !version.contains('-') && v.path().join(format!("{name}.deps.json")).is_file()
        })
    })
}

/// Where the apphost looks: `DOTNET_ROOT_X64` or `DOTNET_ROOT` alone when
/// set, else the registered install location and `%ProgramFiles%\dotnet`.
pub fn dotnet_roots(env: impl Fn(&str) -> Option<String>, registered: Option<PathBuf>) -> Vec<PathBuf> {
    let get = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(root) = get("DOTNET_ROOT_X64").or_else(|| get("DOTNET_ROOT")) {
        return vec![root];
    }
    let program_files = get("ProgramW6432").or_else(|| get("ProgramFiles"));
    registered.into_iter().chain(program_files.map(|p| p.join("dotnet"))).collect()
}

/// True when starting the core in `core_dir` would fail for lack of .NET.
pub fn missing_for(core_dir: &Path, roots: &[PathBuf]) -> bool {
    !is_self_contained(core_dir) && !roots.iter().any(|r| has_desktop_runtime(r))
}

#[cfg(windows)]
pub fn missing(core_dir: &Path) -> bool {
    missing_for(core_dir, &dotnet_roots(|k| std::env::var(k).ok(), registered_location()))
}

/// `InstallLocation` of the x64 runtime; the installer writes it to the 32-bit view.
#[cfg(windows)]
fn registered_location() -> Option<PathBuf> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(key: isize, sub_key: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut u16, bytes: *mut u32) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    const RRF_SUBKEY_WOW6432KEY: u32 = 0x0002_0000;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let sub_key = wide(r"SOFTWARE\dotnet\Setup\InstalledVersions\x64");
    let value = wide("InstallLocation");
    let mut data = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&data) as u32;
    // SAFETY: the strings are NUL-terminated and `bytes` is the size of `data`.
    let status = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, sub_key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY, std::ptr::null_mut(), data.as_mut_ptr(), &mut bytes)
    };
    if status != 0 {
        return None;
    }
    let len = data.iter().position(|&c| c == 0).unwrap_or(data.len());
    Some(PathBuf::from(String::from_utf16_lossy(&data[..len])))
}

/// Opens the official installer download in the default browser. Nothing is
/// installed until the user runs what they downloaded.
pub fn open_installer_download() -> std::io::Result<()> {
    let opener = if cfg!(windows) { "explorer.exe" } else { "xdg-open" };
    std::process::Command::new(opener).arg(INSTALLER_URL).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ds4zima-runtime-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn install(root: &Path, name: &str, version: &str) {
        let d = root.join("shared").join(name).join(version);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("{name}.deps.json")), "{}").unwrap();
    }

    #[test]
    fn needs_a_released_ten_of_both_frameworks() {
        let root = temp("versions");
        assert!(!has_desktop_runtime(&root));
        install(&root, "Microsoft.NETCore.App", "10.0.10");
        assert!(!has_desktop_runtime(&root), "the base runtime alone is not enough");
        install(&root, "Microsoft.WindowsDesktop.App", "8.0.20");
        install(&root, "Microsoft.WindowsDesktop.App", "10.0.0-rc.2");
        fs::create_dir_all(root.join("shared/Microsoft.WindowsDesktop.App/10.0.1")).unwrap();
        assert!(!has_desktop_runtime(&root), "old, preview and empty folders do not count");
        install(&root, "Microsoft.WindowsDesktop.App", "10.0.10");
        assert!(has_desktop_runtime(&root));
    }

    #[test]
    fn self_contained_cores_need_nothing() {
        let core = temp("selfcontained");
        assert!(missing_for(&core, &[]));
        fs::create_dir_all(core.join("Runtime")).unwrap();
        fs::write(core.join("Runtime/coreclr.dll"), "").unwrap();
        assert!(!missing_for(&core, &[]));
    }

    #[test]
    fn dotnet_root_overrides_the_installed_locations() {
        let env = |k: &str| match k {
            "DOTNET_ROOT" => Some("/custom".to_owned()),
            "ProgramFiles" => Some("/pf".to_owned()),
            _ => None,
        };
        assert_eq!(dotnet_roots(env, Some("/reg".into())), [PathBuf::from("/custom")]);
        let env = |k: &str| (k == "ProgramFiles").then(|| "/pf".to_owned());
        assert_eq!(dotnet_roots(env, Some("/reg".into())), [PathBuf::from("/reg"), PathBuf::from("/pf/dotnet")]);
    }
}
