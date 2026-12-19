# Cleanup catalog

Generated from `catalog/*.toml`. Order matters: a path belongs to the first rule that matches.

## Linux

| Rule | Level | Paths | What it is |
|---|---|---|---|
| Old temporary files | safe | `/tmp/*` `/var/tmp/*` | Files programs left in the temporary folder and have not modified in a week. |
| Thumbnails | safe | `~/.cache/thumbnails` | Previews of images and videos made by the file manager. |
| Graphics shader cache | safe | `~/.cache/mesa_shader_cache*` | Compiled shaders of the graphics driver. |
| NVIDIA shader cache | safe | `~/.cache/nvidia/GLCache` | Compiled shaders of the NVIDIA driver. |
| Firefox cache | safe | `~/.cache/mozilla/firefox/*/cache2` | Copies of pages and images that Firefox saved to load sites faster. |
| Chromium cache | safe | `~/.cache/chromium/*/Cache` | Copies of pages and images that Chromium saved to load sites faster. |
| Google Chrome cache | safe | `~/.cache/google-chrome/*/Cache` | Copies of pages and images that Google Chrome saved to load sites faster. |
| Brave cache | safe | `~/.cache/BraveSoftware/Brave-Browser/*/Cache` | Copies of pages and images that Brave saved to load sites faster. |
| Browsing history | review | `~/.config/chromium/*/History` `~/.config/google-chrome/*/History` | Pages you visited in Chromium or Chrome. |
| Cookies | review | `~/.config/chromium/*/Cookies` `~/.config/google-chrome/*/Cookies` | Site sessions of Chromium or Chrome. Removing them signs you out. |
| Firefox saved sessions | review | `~/.mozilla/firefox/*/sessionstore-backups` | Backups of open tabs. |
| npm download cache | safe | `~/.npm/_cacache` | Packages npm already downloaded. |
| pip download cache | safe | `~/.cache/pip` | Packages pip already downloaded. |
| Cargo download cache | safe | `~/.cargo/registry/cache` | Packages Cargo already downloaded. |
| Gradle download cache | safe | `~/.gradle/caches` | Packages Gradle already downloaded. |
| node_modules of a project | review |  | Dependencies installed for a JavaScript project. |
| Rust build folder | review |  | Compiled output of a Rust project. |
| Item in the trash | review | `~/.local/share/Trash/files/*` | Something you already sent to the trash. |
| Broken link | review | `~/.local/bin/*` `~/.local/share/applications/*` | A shortcut that points to something that no longer exists. |
| Data of an application that is not installed | review | `~/.config/*` `~/.local/share/*` | No installed program matches this name and it has not changed in six months. |
| Cache of an application | review | `~/.cache/*` | A folder in the cache location that no specific rule covers. |

## Windows

| Rule | Level | Paths | What it is |
|---|---|---|---|
| Old temporary files | safe | `{temp}/*` | Files programs left in the temporary folder and have not modified in a week. |
| Old temporary files | safe | `{windir}/Temp/*` | Files programs left in the temporary folder and have not modified in a week. |
| Thumbnails | safe | `{local}/Microsoft/Windows/Explorer/thumbcache_*.db` | Previews made by File Explorer. |
| DirectX shader cache | safe | `{local}/D3DSCache` | Compiled shaders of DirectX. |
| Firefox cache | safe | `{local}/Mozilla/Firefox/Profiles/*/cache2` | Copies of pages and images that Firefox saved to load sites faster. |
| Google Chrome cache | safe | `{local}/Google/Chrome/User Data/*/Cache` | Copies of pages and images that Google Chrome saved to load sites faster. |
| Microsoft Edge cache | safe | `{local}/Microsoft/Edge/User Data/*/Cache` | Copies of pages and images that Microsoft Edge saved to load sites faster. |
| Brave cache | safe | `{local}/BraveSoftware/Brave-Browser/User Data/*/Cache` | Copies of pages and images that Brave saved to load sites faster. |
| Browsing history | review | `{local}/Google/Chrome/User Data/*/History` `{local}/Microsoft/Edge/User Data/*/History` | Pages you visited in Chrome or Edge. |
| Error reports | safe | `{local}/Microsoft/Windows/WER/ReportArchive` | Archived reports of past crashes. |
| Crash dumps | safe | `{local}/CrashDumps` | Memory dumps of applications that crashed. |
| npm download cache | safe | `{local}/npm-cache/_cacache` | Packages npm already downloaded. |
| pip download cache | safe | `{local}/pip/Cache` | Packages pip already downloaded. |
| Cargo download cache | safe | `~/.cargo/registry/cache` | Packages Cargo already downloaded. |
| Gradle download cache | safe | `~/.gradle/caches` | Packages Gradle already downloaded. |
| node_modules of a project | review |  | Dependencies installed for a JavaScript project. |
| Rust build folder | review |  | Compiled output of a Rust project. |
| Data of an application that is not installed | review | `{roaming}/*` | No installed program matches this name and it has not changed in six months. |
| Cache of an application | review | `{local}/*/Cache` | A folder in the cache location that no specific rule covers. |

## macOS

| Rule | Level | Paths | What it is |
|---|---|---|---|
| Old temporary files | safe | `{temp}/*` | Files programs left in the temporary folder and have not modified in a week. |
| Firefox cache | safe | `~/Library/Caches/Firefox/Profiles/*/cache2` | Copies of pages and images that Firefox saved to load sites faster. |
| Google Chrome cache | safe | `~/Library/Caches/Google/Chrome/*/Cache` | Copies of pages and images that Google Chrome saved to load sites faster. |
| Safari cache | safe | `~/Library/Caches/com.apple.Safari` | Copies of pages and images that Safari saved to load sites faster. |
| Old application logs | safe | `~/Library/Logs/*` | Logs and diagnostic reports older than a month. |
| Xcode DerivedData | safe | `~/Library/Developer/Xcode/DerivedData` | Build products and indexes of Xcode. |
| Homebrew downloads | safe | `~/Library/Caches/Homebrew` | Installers Homebrew already downloaded. |
| npm download cache | safe | `~/.npm/_cacache` | Packages npm already downloaded. |
| pip download cache | safe | `~/Library/Caches/pip` | Packages pip already downloaded. |
| Cargo download cache | safe | `~/.cargo/registry/cache` | Packages Cargo already downloaded. |
| Gradle download cache | safe | `~/.gradle/caches` | Packages Gradle already downloaded. |
| node_modules of a project | review |  | Dependencies installed for a JavaScript project. |
| Rust build folder | review |  | Compiled output of a Rust project. |
| Item in the trash | review | `~/.Trash/*` | Something you already sent to the trash. |
| Data of an application that is not installed | review | `~/Library/Application Support/*` | No installed program matches this name and it has not changed in six months. |
| Cache of an application | review | `~/Library/Caches/*` | A folder in the cache location that no specific rule covers. |

System commands are listed in `catalog/commands.toml`.
