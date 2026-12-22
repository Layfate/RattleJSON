// Builds rattlejson.wasm from the C interface. It needs Rust, and its
// WebAssembly target: rustup target add wasm32-unknown-unknown
import { execFileSync } from 'node:child_process';
import { copyFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const target = 'wasm32-unknown-unknown';
execFileSync('cargo', ['build', '--release', '-p', 'rattlejson-c', '--target', target], {
  cwd: root,
  stdio: 'inherit',
});
copyFileSync(
  new URL(`../../target/${target}/release/rattlejson_c.wasm`, import.meta.url),
  new URL('rattlejson.wasm', import.meta.url),
);
