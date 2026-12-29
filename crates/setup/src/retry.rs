// SPDX-License-Identifier: MIT
//! Keep an interrupted guided download without mixing it with the next attempt.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn preserve(folder: &Path, driver: &Path) -> io::Result<PathBuf> {
    let metadata = fs::symlink_metadata(folder)?;
    if !metadata.is_dir() || is_link(&metadata) {
        return Err(io::Error::other(
            "Expected an ordinary driver-download directory. Nothing was moved.",
        ));
    }

    // A download may have completed while the wizard was asking for approval.
    match fs::symlink_metadata(driver) {
        Ok(_) => {
            return Err(io::Error::other(
                "The driver path now exists. Choose Download and check again.",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    // Reserve a fresh parent, so a previous attempt is never replaced.
    let mut number = 1;
    let backup = loop {
        let path = folder.with_file_name(format!("incomplete-download-{number}"));
        match fs::create_dir(&path) {
            Ok(()) => break path,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    };
    let saved = backup.join("driver-download");
    if let Err(error) = fs::rename(folder, &saved) {
        // Only remove the empty parent we just reserved.
        let _ = fs::remove_dir(&backup);
        return Err(error);
    }
    Ok(saved)
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_preserves_previous_attempts_and_refuses_a_completed_download() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("magic-scroll-retry-{}", std::process::id()));
        fs::create_dir(&root)?;
        let download = root.join("driver-download");
        let driver = download.join("driver");
        for attempt in 1..=2 {
            fs::create_dir(&download)?;
            fs::write(download.join("partial"), [attempt])?;
            let saved = preserve(&download, &driver)?;
            assert!(!download.exists());
            assert_eq!(fs::read(saved.join("partial"))?, [attempt]);
        }
        fs::create_dir(&download)?;
        fs::write(&driver, b"complete")?;
        assert!(preserve(&download, &driver).is_err());
        assert_eq!(fs::read(&driver)?, b"complete");
        assert_eq!(
            fs::read(root.join("incomplete-download-1/driver-download/partial"))?,
            [1]
        );
        fs::remove_dir_all(root)
    }
}
