// Windows portable server. Always create a new data directory and loopback endpoint.
// The test never connects to an existing server or installs a Windows service.
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { randomBytes } from 'node:crypto'
import { spawn, spawnSync } from 'node:child_process'
import { createServer } from 'node:net'
import { once } from 'node:events'
import { tmpdir } from 'node:os'
import { resolve, join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'

export async function withDatabase(test) {
  const bin = resolve(process.env.SCOUT_MARIADB_BIN || '.work/scout-build/mariadb-11.4.14-winx64/bin')
  const paths = ['mariadb-install-db', 'mariadbd', 'mariadb', 'mariadb-admin'].map((name) =>
    join(bin, name + '.exe')
  )
  if (!paths.every((p) => existsSync(p)))
    throw Error('Set SCOUT_MARIADB_BIN to the bin directory of a portable MariaDB for Windows.')
  const probe = createServer()
  probe.listen(0, '127.0.0.1')
  await once(probe, 'listening')
  const port = probe.address().port
  await new Promise((done) => probe.close(done))
  const [install, server, client, admin] = paths
  const home = mkdtempSync(join(tmpdir(), 'scout-maria-'))
  const data = join(home, 'data')
  const password = randomBytes(24).toString('hex')
  const cfg = { encoding: 'utf8', windowsHide: true, cwd: home, timeout: 45000 }
  const cli = [
    '--no-defaults',
    '--protocol=tcp',
    '--host=127.0.0.1',
    '--port=' + port,
    '--connect-timeout=2',
    '--user=root',
  ]
  const env = { ...process.env, MYSQL_PWD: password }
  const run = (input, db = true) =>
    spawnSync(client, [...cli, '--batch', '--raw', '--skip-column-names', ...(db ? ['scout_check'] : [])], {
      ...cfg,
      env,
      input,
    })
  function query(input, db = true) {
    const result = run(input, db)
    if (result.status !== 0)
      throw Error((result.stderr || 'MariaDB command failed').replaceAll(password, '[redacted]'))
    return result.stdout.replaceAll('\r', '').trim()
  }
  let proc
  let failure
  try {
    // On Windows the installer starts a child database bootstrap. Allow time for a busy disk.
    const init = spawnSync(
      install,
      ['--datadir=' + data, '--password=' + password, '--port=' + port, '--silent'],
      { ...cfg, timeout: 180000 }
    )
    if (init.error) throw Error('Portable database initialization did not finish. ' + init.error.code)
    if (init.status !== 0)
      throw Error(
        'Portable database initialization failed. ' +
          String(init.stderr ?? '').replaceAll(password, '[redacted]')
      )
    proc = spawn(
      server,
      [
        '--no-defaults',
        '--datadir=' + data,
        '--bind-address=127.0.0.1',
        '--port=' + port,
        '--skip-name-resolve',
        '--console',
        '--max-connections=20',
        '--innodb-buffer-pool-size=32M',
      ],
      { windowsHide: true, cwd: home, stdio: ['ignore', 'ignore', 'pipe'] }
    )
    let log = ''
    proc.stderr.on('data', (data) => {
      log = (log + data).slice(-900)
    })
    for (let n = 0; n < 60; n++) {
      await delay(200)
      if (proc.exitCode !== null) throw Error('Temporary database stopped. ' + log)
      if (run('SELECT 1;', false).status === 0) break
      if (n === 59) throw Error('Temporary database did not start. ' + log)
    }
    query(
      "CREATE DATABASE scout_check CHARACTER SET utf8mb4; CREATE USER 'fixture'@'127.0.0.1' IDENTIFIED BY '" +
        password +
        "'; GRANT ALL PRIVILEGES ON scout_check.* TO 'fixture'@'127.0.0.1';",
      false
    )
    const connection = 'mysql://fixture:' + password + '@127.0.0.1:' + port + '/scout_check?charset=utf8mb4'
    return await test({ query, connection })
  } catch (error) {
    failure = error
    throw error
  } finally {
    if (proc && proc.exitCode === null) {
      const closed = once(proc, 'exit')
      spawnSync(admin, [...cli, 'shutdown'], { ...cfg, timeout: 12000, env })
      const timer = setTimeout(() => proc.kill(), 5000)
      await closed
      clearTimeout(timer)
    }
    await removeFixture(home, failure)
  }
}

async function removeFixture(home, failure) {
  // The installer and antivirus may release file handles a few ticks after process exit.
  for (let attempt = 0; attempt < 30; attempt++) {
    try {
      rmSync(home, { recursive: true, force: true })
      break
    } catch (err) {
      if (attempt === 29 || !['EBUSY', 'ENOTEMPTY', 'EPERM', 'EACCES'].includes(err.code)) {
        if (failure) throw new AggregateError([failure, err], 'Database test and cleanup failed.')
        throw err
      }
      await delay(500)
    }
  }
}
