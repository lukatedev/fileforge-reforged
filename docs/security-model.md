# Security model

- A plan is an immutable list with a hash. The person confirms that hash; a changed plan needs a new confirmation.
- Before each action the item is checked again: identity, size, date, protection and open applications. Anything that changed is skipped and reported.
- Symlinks and junctions are not followed and other disks are not entered unless chosen.
- The journal is written before and after each action, so an interrupted run is recovered on the next start.
- The window and the command line tool do not ask for administrator rights. A separate helper receives the identifier of an allowed action and a digest, never paths or commands, and validates again.
- On Linux and macOS the helper is only elevated when it and every folder above it belong to root and nobody else can write them. On Windows the installer places it under Program Files.
- External programs run with absolute paths, separate arguments, a clean environment and no shell.
- File names are untrusted: they are escaped in reports, cleaned in terminal output and treated as data in AI prompts.

What it does not defend against: another program already running as your user can do anything you can, including replacing an unprivileged installation.
