//! A service over a temporary home with a few things to find.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Mutex;

use reforged_app::{KeyStore, Service};
use reforged_core::Env;
use reforged_core::system::Host;

/// No program exists here, so no real command can ever run.
pub struct NoHost;

impl Host for NoHost {
    fn exists(&self, _: &str) -> bool {
        false
    }
    fn output(&self, _: &str, _: &[&str]) -> io::Result<String> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn elevate(&self, _: &str, _: &str) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
    fn remove_old(&self, _: &str, _: u64) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

#[derive(Default)]
pub struct Memory(Mutex<Option<String>>);

impl KeyStore for Memory {
    fn get(&self) -> Result<Option<String>, reforged_app::AiError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set(&self, key: &str) -> Result<(), reforged_app::AiError> {
        *self.0.lock().unwrap() = Some(key.into());
        Ok(())
    }
    fn delete(&self) -> Result<(), reforged_app::AiError> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

fn file(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// Example content on all three systems, all below `root`.
pub fn service(root: &Path) -> Service {
    let env = Env::under(root);
    for dir in ["pip", "thumbnails", "mesa_shader_cache"] {
        file(
            &env.home.join(".cache").join(dir).join("a/data.bin"),
            40_000,
        );
        file(&env.local.join(dir).join("cache/data.bin"), 40_000);
    }
    file(&env.local.join("pip/Cache/a/data.bin"), 40_000);
    file(&env.home.join("Library/Caches/pip/a/data.bin"), 40_000);
    file(&env.home.join(".npm/_cacache/index/a"), 30_000);
    file(&env.local.join("npm-cache/_cacache/index/a"), 30_000);
    file(&env.home.join("code/site/package.json"), 2);
    file(
        &env.home.join("code/site/node_modules/left/index.js"),
        90_000,
    );
    file(&env.home.join("Downloads/holiday.jpg"), 5_000);
    file(&env.home.join("Downloads/holiday copy.jpg"), 5_000);
    file(&env.home.join("Downloads/invoice.pdf"), 3_000);
    fs::create_dir_all(env.home.join("Downloads/empty")).unwrap();
    Service::new(
        root.join("data"),
        env,
        Box::new(NoHost),
        Box::new(Memory::default()),
    )
    .unwrap()
}
