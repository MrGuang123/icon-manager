import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { spawnSync } from 'node:child_process'

const config = {
  bundle: {
    createUpdaterArtifacts: false,
    macOS: { signingIdentity: process.env.APPLE_SIGNING_IDENTITY || '-' },
  },
}

const localTauriBin = resolve(process.cwd(), 'node_modules/.bin/tauri')
const tauriCommand = existsSync(localTauriBin) ? localTauriBin : 'tauri'

const result = spawnSync(
  tauriCommand,
  ['build', '--bundles', 'app', '--config', JSON.stringify(config), ...process.argv.slice(2)],
  {
    env: process.env,
    stdio: 'inherit',
  },
)
if (result.error) {
  console.error(result.error.message)
}
process.exitCode = result.status ?? 1
