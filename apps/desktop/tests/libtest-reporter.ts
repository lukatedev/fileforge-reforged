import type { Reporter, TestCase, TestResult } from '@playwright/test/reporter';

/** Prints results the way libtest does, so `cargo xtask verify` reads both alike. */
export default class implements Reporter {
  onTestEnd(test: TestCase, result: TestResult) {
    const name = test.title.toLowerCase().replace(/[^a-z0-9]+/g, '_');
    const outcome = { passed: 'ok', skipped: 'ignored', failed: 'FAILED', timedOut: 'FAILED', interrupted: 'FAILED' };
    process.stdout.write(`test ${name} ... ${outcome[result.status]}\n`);
    for (const error of result.errors) process.stdout.write(`${error.message}\n`);
  }
}
