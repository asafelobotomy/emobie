//! How this copy of emobie was installed, which decides what an update notice says. emobie
//! never updates itself: the AUR package is pacman's to update, and a copy built from source
//! is its builder's.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallKind {
    /// Built from source or run from a folder of your own.
    Native,
    /// Installed under /usr by a package manager (pacman, from the AUR): updates come from
    /// there.
    System,
}

pub fn detect_install_kind() -> InstallKind {
    std::env::current_exe().map_or(InstallKind::Native, |exe| kind_of(&exe))
}

fn kind_of(exe: &std::path::Path) -> InstallKind {
    if exe.starts_with("/usr") {
        InstallKind::System
    } else {
        InstallKind::Native
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_copy_under_usr_is_the_package_managers() {
        assert_eq!(kind_of(Path::new("/usr/bin/emobie")), InstallKind::System);
        assert_eq!(
            kind_of(Path::new("/usr/local/bin/emobie")),
            InstallKind::System
        );
        assert_eq!(
            kind_of(Path::new("/home/u/emobie/target/release/emobie")),
            InstallKind::Native
        );
        assert_eq!(kind_of(Path::new("/usrx/emobie")), InstallKind::Native);
    }
}
