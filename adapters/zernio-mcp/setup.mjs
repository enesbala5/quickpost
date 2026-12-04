// Generate a local manifest; no credential reads, provider calls or writes to Quickpost state.
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [directory, executable, ...accounts] = process.argv.slice(2);
if (!directory || !executable?.startsWith('/') || accounts.length === 0 ||
    new Set(accounts.map(value => value.toLowerCase())).size !== accounts.length ||
    accounts.some(value => !/^[A-Za-z0-9_-]{1,128}\/[A-Za-z0-9_]{1,15}$/.test(value))) {
  console.error('Usage: node setup.mjs DIRECTORY /path/to/zernio-mcp WORKSPACE/HANDLE [WORKSPACE/HANDLE ...]');
  process.exit(2);
}
const manifest = {
  version: 1, id: 'zernio', type: 'publisher', name: 'Zernio', methods: [{id:'post', label:'Post', schedule:true}, {id:'draft', label:'Draft', schedule:true}],
  command: ['node', fileURLToPath(new URL('./index.mjs', import.meta.url)), executable],
  targets: accounts.map(accountId => ({
    platformId: 'x', accountId, label: 'X', accountLabel: `@${accountId.split('/')[1]}`, icon: '𝕏',
  })),
};
await mkdir(directory, { recursive: true });
await writeFile(join(directory, 'quickpost.json'), `${JSON.stringify(manifest, null, 2)}\n`, { flag: 'wx' });
