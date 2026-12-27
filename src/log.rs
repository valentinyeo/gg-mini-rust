use std::{
    fs::{self, File},
    io::{self, Write},
    path::PathBuf,
    sync::Arc,
    time::Instant,
};

/// `%LOCALAPPDATA%\gg-mini\log.txt`, restarted on every launch. Logging never
/// stops the app.
#[derive(Clone)]
pub struct Log {
    file: Option<Arc<File>>,
    started: Instant,
}

impl Log {
    pub fn open() -> Log {
        let file = std::env::var_os("LOCALAPPDATA").and_then(|base| {
            let folder = PathBuf::from(base).join("gg-mini");
            fs::create_dir_all(&folder).ok()?;
            File::create(folder.join("log.txt")).ok()
        });
        Log { file: file.map(Arc::new), started: Instant::now() }
    }

    pub fn line(&self, text: &str) {
        if let Some(file) = &self.file {
            let line = format!("{:>9.3}s {text}\n", self.started.elapsed().as_secs_f32());
            let _ = file.as_ref().write_all(line.as_bytes());
        }
    }

    pub fn outcome(&self, action: &str, result: io::Result<&str>) {
        match result {
            Ok(outcome) => self.line(&format!("{action}: {outcome}")),
            Err(error) => self.line(&format!("{action} FAILED: {error}")),
        }
    }
}
