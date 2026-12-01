import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { spawnSync } from 'node:child_process'

const hasSigningKey = Boolean(
  process.env.TAURI_SIGNING_PRIVATE_KEY || process.env.TAURI_SIGNING_PRIVATE_KEY_PATH,
)

const config = {
  bundle: {
    createUpdaterArtifacts: hasSigningKey,
    macOS: { signingIdentity: process.env.APPLE_SIGNING_IDENTITY || '-' },
  },
}

const localTauriBin = resolve(process.cwd(), 'node_modules/.bin/tauri')
const tauriCommand = existsSync(localTauriBin) ? localTauriBin : 'tauri'

const result = spawnSync(
  tauriCommand,
  ['build', '--bundles', 'dmg', '--config', JSON.stringify(config), ...process.argv.slice(2)],
  {
    // Tauri's CI mode skips Finder automation when arranging the disk image.
    env: { ...process.env, CI: 'true' },
    stdio: 'inherit',
  },
)
if (result.error) {
  console.error(result.error.message)
}
process.exitCode = result.status ?? 1
