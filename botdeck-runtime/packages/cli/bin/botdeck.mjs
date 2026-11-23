#!/usr/bin/env node
import { runCli } from '../lib/cli.mjs'

runCli(process.argv.slice(2)).catch((err) => {
  const message = err instanceof Error ? err.message : String(err)
  console.error(`botdeck: ${message}`)
  process.exitCode = 1
})
