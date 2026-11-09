use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub sites_file: PathBuf,
    pub settings_file: PathBuf,
    pub caddyfile: PathBuf,
    pub caddy_storage: PathBuf,
    pub mailpit_dir: PathBuf,
    pub mysql_data: PathBuf,
    pub mysql_socket: PathBuf,
}

impl AppPaths {
    pub fn resolve(app: &AppHandle) -> io::Result<Self> {
        let data_root = app
            .path()
            .data_dir()
            .map_err(|err| io::Error::other(err.to_string()))?;
        migrate_legacy_data_dir(&data_root)?;
        let base = data_root.join("Nodevan");
        let paths = Self {
            data_dir: base.clone(),
            sites_file: base.join("sites.json"),
            settings_file: base.join("settings.json"),
            caddyfile: base.join("Caddyfile"),
            caddy_storage: base.join("caddy"),
            mailpit_dir: base.join("mailpit"),
            mysql_data: base.join("mysql-data"),
            mysql_socket: PathBuf::from("/tmp/nodevan-mysql.sock"),
        };
        paths.ensure()?;
        Ok(paths)
    }

    pub fn ensure(&self) -> io::Result<()> {
        fs::create_dir_all(&self.data_dir)?;
        fs::create_dir_all(&self.caddy_storage)?;
        fs::create_dir_all(&self.mailpit_dir)?;
        fs::create_dir_all(&self.mysql_data)?;
        Ok(())
    }

    /// Caddy's own PKI root. Nodevan exposes branded aliases next to it.
    fn caddy_ca_root(&self) -> PathBuf {
        self.caddy_storage
            .join("pki")
            .join("authorities")
            .join("local")
            .join("root.crt")
    }

    fn caddy_ca_key(&self) -> PathBuf {
        self.caddy_storage
            .join("pki")
            .join("authorities")
            .join("local")
            .join("root.key")
    }

    pub fn branded_ca_pem(&self) -> PathBuf {
        self.data_dir.join("nodevan-root-ca.pem")
    }

    pub fn branded_ca_key(&self) -> PathBuf {
        self.data_dir.join("nodevan-root-ca.key")
    }

    /// Exposes the CA under the brand filenames. Symlinks keep the alias in
    /// sync if Caddy ever regenerates its local authority.
    pub fn sync_ca_aliases(&self) {
        let _ = alias_file(&self.caddy_ca_root(), &self.branded_ca_pem());
        let _ = alias_file(&self.caddy_ca_key(), &self.branded_ca_key());
    }

    pub fn ca_root(&self) -> PathBuf {
        let branded = self.branded_ca_pem();
        if branded.exists() {
            branded
        } else {
            self.caddy_ca_root()
        }
    }

    pub fn ca_exists(&self) -> bool {
        self.ca_root().exists()
    }
}

fn alias_file(source: &Path, target: &Path) -> io::Result<()> {
    if target.exists() || !source.exists() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        if std::os::unix::fs::symlink(source, target).is_ok() {
            return Ok(());
        }
    }
    fs::copy(source, target)?;
    Ok(())
}

fn migrate_legacy_data_dir(root: &Path) -> io::Result<()> {
    let new_dir = root.join("Nodevan");
    let legacy_dir = root.join("NodeHerd");
    if new_dir.exists() || !legacy_dir.exists() {
        return Ok(());
    }
    if fs::rename(&legacy_dir, &new_dir).is_err() {
        copy_dir_all(&legacy_dir, &new_dir)?;
    }
    // The old Caddy CA carries the working-title name. Regenerate it under the
    // Nodevan CN on first use so `trust` installs the branded authority.
    let old_ca = new_dir
        .join("caddy")
        .join("pki")
        .join("authorities")
        .join("local");
    if old_ca.exists() {
        let _ = fs::remove_dir_all(old_ca);
    }
    Ok(())
}

fn copy_dir_all(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let destination = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), &destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_directory() {
        let root =
            std::env::temp_dir().join(format!("nodevan-paths-{}", uuid::Uuid::new_v4().simple()));
        let legacy = root.join("NodeHerd");
        fs::create_dir_all(legacy.join("caddy")).unwrap();
        fs::write(legacy.join("settings.json"), "{}").unwrap();

        migrate_legacy_data_dir(&root).unwrap();
        assert!(!legacy.exists());
        assert!(root.join("Nodevan").join("settings.json").exists());
        assert!(root.join("Nodevan").join("caddy").is_dir());
        let _ = fs::remove_dir_all(root);
    }
}
