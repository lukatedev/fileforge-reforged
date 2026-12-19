# FileForge Reforged

Find what is left over on your computer and clean only what you confirm. A desktop app and a command line tool for Linux, Windows and macOS.

[Español](README.es.md)

![The Clean screen with findings grouped by area, each with its level and size](docs/images/clean.png)

The screenshot shows test data.

## What it does

- Finds caches, temporary files, logs, developer build folders, trash and leftovers, and says what each one is, who made it and what happens if it is removed.
- Shows a disk map and the largest files, with filters by name, extension, category, size, age, level and tag.
- Finds identical files, confirmed byte by byte before anything is moved.
- Organizes folders with rules, previews every move and can undo it. It can watch a folder.
- Turns startup entries off and on, and lists installed programs.

## What it touches and what it does not

Nothing changes without a plan you have seen and confirmed. Each finding has a level:

| Level | Meaning |
|---|---|
| Safe | A known rule, content that is rebuilt. Comes selected |
| Review | May be left over, but only you know. Never comes selected |
| Protected | System folders, keys, credentials, browser profiles, repositories, databases, virtual machines. Cannot be selected |

Safe caches are deleted. Personal files, duplicates and Review findings go to a quarantine for 30 days, from where they can be restored. Restoring never overwrites a file.

The app does not clean the Windows registry, is not an antivirus, does not update drivers, does not "boost" memory and does not erase securely. See [why](#why-there-is-no-registry-cleaner).

## Install

Download the installer for your system from the [latest release](https://github.com/lukatedev/fileforge-reforged/releases/latest) and verify it first.

| System | File |
|---|---|
| Debian, Ubuntu | `FileForge-Reforged_0.1.0_amd64.deb` |
| Fedora | `FileForge-Reforged-0.1.0-1.x86_64.rpm` |
| Other Linux x86_64, including Arch | `FileForge-Reforged_0.1.0_amd64.AppImage` |
| Windows x86_64 | `FileForge-Reforged_0.1.0_x64-setup.exe` |
| macOS, Apple silicon | `FileForge-Reforged_0.1.0_aarch64.dmg` |
| macOS, Intel | `FileForge-Reforged_0.1.0_x64.dmg` |

### Verify the download

```console
$ sha256sum --check --ignore-missing SHA256SUMS      # Linux
$ shasum -a 256 --check --ignore-missing SHA256SUMS  # macOS
PS> Get-FileHash FileForge-Reforged_0.1.0_x64-setup.exe   # Windows, compare with SHA256SUMS
```

With the [GitHub CLI](https://cli.github.com) you can also check that the file was built by this repository:

```console
$ gh attestation verify <file> --repo lukatedev/fileforge-reforged
```

### The warning on first start

The installers are not signed with a paid certificate.

- Windows shows a SmartScreen warning. After verifying the file, choose "More info" and then "Run anyway".
- macOS blocks the first start. After verifying the file, try to open the app, then go to System Settings, Privacy & Security, and choose "Open Anyway".

Keep those protections on; the steps above allow this one program.

## First use

1. Open **Clean** and press **Analyze**. Analysis only reads.
2. Open **Details** on anything you do not recognize.
3. Press **Review plan**, read it, and confirm.
4. **History** lists what was done and restores from quarantine.

## Command line

The command line tool is built from source. It never runs anything until you give back the hash of the plan you reviewed.

```console
$ fileforge scan ~/Downloads
$ fileforge cleanup
$ fileforge plan ~/Downloads/old-video.mp4 --out plan.json
$ fileforge apply plan.json --confirm <hash>
$ fileforge restore
```

## AI and privacy

No account, no telemetry, no ads. It works without a connection.

A small local model comments on folders the catalog does not know. It runs inside the app and is often unsure; the [model card](docs/MODEL_CARD.md) says how often it is wrong.

You may also connect an external AI: Anthropic, or any server with an OpenAI compatible API such as Ollama or LM Studio. It is off by default. Before anything is sent you see the exact request: anonymized paths, kind, size and date, never file contents. AI can only explain or make a finding more cautious. See [AI and skills](docs/ai.md).

## Limits of 0.1.0

- Package cleanup covers Arch, Debian, Ubuntu and Fedora. Elsewhere it is turned off.
- Administrator actions need the .deb, .rpm or Windows installer; the AppImage cannot run them.
- Docker, Flatpak, Homebrew and Recycle Bin actions are confirmed by the kind of data they remove, not item by item, and cannot be undone.
- Programs are uninstalled from the app only on Windows. Elsewhere it shows the command to run.
- Do not run the app as administrator. It never asks to.
- Automated tests run on CI virtual machines. It has not been tried on a wide range of real computers.

## Why there is no registry cleaner

Microsoft [does not support](https://support.microsoft.com/en-us/topic/microsoft-support-policy-for-the-use-of-registry-cleaning-utilities-0485f4df-9520-3691-2461-7b0fd54e8b3a) registry cleaning utilities: a wrong removal can require reinstalling Windows, and there is no measurable space or speed to gain.

## Build from source

You need the toolchain in `rust-toolchain.toml` (rustup installs it), Node 26 and pnpm. On Linux you also need the WebKitGTK 4.1, GTK 3 and librsvg development packages.

```sh
git clone https://github.com/lukatedev/fileforge-reforged
cd fileforge-reforged
cargo build --release -p reforged-cli
cd apps/desktop
pnpm install --frozen-lockfile
pnpm build
cd ../..
cargo build --release -p reforged-desktop --features custom-protocol
```

More in [development](docs/development.md), [architecture](docs/architecture.md), [security model](docs/security-model.md), [cleanup catalog](docs/cleanup-catalog.md) and [design](docs/DESIGN.md).

## Thanks

The interface was designed with [Unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky, used under CC BY 4.0.

## License

[GPL-3.0-only](LICENSE).
