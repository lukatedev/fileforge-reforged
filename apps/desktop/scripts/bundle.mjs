// Builds the helper, places it where Tauri expects it and builds the installers.
// Usage: node scripts/bundle.mjs <target-triple> <bundles>
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';

const [target, bundles] = process.argv.slice(2);
const windows = target.includes('windows');
const extension = windows ? '.exe' : '';
const run = (program, args) => execFileSync(program, args, { stdio: 'inherit', shell: windows });

run('cargo', ['build', '--release', '--locked', '-p', 'reforged-helper', '--target', target]);
mkdirSync('src-tauri/binaries', { recursive: true });
copyFileSync(
  `../../target/${target}/release/reforged-helper${extension}`,
  `src-tauri/binaries/reforged-helper-${target}${extension}`,
);
run('pnpm', ['tauri', 'build', '--target', target, '--bundles', bundles, '--config', 'src-tauri/tauri.bundle.conf.json']);
