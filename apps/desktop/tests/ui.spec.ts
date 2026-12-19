import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const screens = ['summary', 'clean', 'space', 'duplicates', 'organize', 'system', 'history', 'settings'];

async function engine(page: Page, method: string, params: object = {}) {
  const response = await page.request.post('http://127.0.0.1:1431', {
    data: { method, params },
    headers: { origin: 'http://127.0.0.1:1430' },
  });
  return (await response.json()).ok;
}

async function open(page: Page, language: 'En' | 'Es', theme: 'Light' | 'Dark') {
  const settings = await engine(page, 'settings');
  await engine(page, 'settings.save', { settings: { ...settings, language, theme } });
  await page.goto('/');
  await expect(page.locator('h1')).toBeVisible();
}

async function go(page: Page, screen: string) {
  await page.keyboard.press(`Control+${screens.indexOf(screen) + 1}`);
  await expect(page.locator('nav [aria-current="page"]')).toBeVisible();
}

/** Fill the screens that start empty, so that their content is checked too. */
async function fill(page: Page, screen: string) {
  const home: string = (await engine(page, 'summary')).home;
  if (screen === 'clean') {
    await page.getByRole('button', { name: /^(Analyze|Analizar)$/ }).click();
    await expect(page.locator('main ul.ledger li').first()).toBeVisible();
  }
  if (screen === 'space' || screen === 'duplicates') {
    await page.locator('main input[list]').fill(`${home}/Downloads`);
    await page.locator('main form button').last().click();
    await expect(page.locator('main ul.ledger li').first()).toBeVisible();
  }
  if (screen === 'space') {
    await page.getByRole('button', { name: /^(Search|Buscar)$/ }).click();
    await expect(page.getByRole('heading', { name: /^(Matches|Coincidencias)/ })).toBeVisible();
  }
}

async function accessible(page: Page) {
  const result = await new AxeBuilder({ page }).analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(' ')}`)).toEqual([]);
}

/** Nothing wider than the window, and no control or heading clips its own text. */
async function uncut(page: Page) {
  const cut = await page.evaluate(() => {
    const wide = document.documentElement.scrollWidth > innerWidth ? ['page scrolls sideways'] : [];
    const clipped = [...document.querySelectorAll('button:not(.map button), h1, h2, label, .num')]
      .filter((e) => e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().right > innerWidth + 1)
      .map((e) => e.textContent?.trim() ?? e.tagName);
    return [...wide, ...clipped];
  });
  expect(cut).toEqual([]);
}

for (const language of ['En', 'Es'] as const) {
  for (const theme of ['Light', 'Dark'] as const) {
    test(`a20 a21 every screen, ${language}, ${theme}`, async ({ page }) => {
      await open(page, language, theme);
      for (const screen of screens) {
        await go(page, screen);
        await fill(page, screen);
        await page.waitForTimeout(200);
        await accessible(page);
        await uncut(page);
        for (const [width, height] of [
          [960, 640],
          [1440, 900],
        ]) {
          await page.setViewportSize({ width, height });
          await page.screenshot({ path: `screenshots/${screen}-${language}-${theme}-${width}.png` });
        }
        await page.setViewportSize({ width: 960, height: 640 });
      }
    });
  }
}

/** Tab until the wanted control has the focus, then press a key on it. */
async function reach(page: Page, name: RegExp, key = 'Enter') {
  for (let i = 0; i < 200; i++) {
    await page.keyboard.press('Tab');
    const focused = await page.evaluate(() => {
      const e = document.activeElement as HTMLInputElement | null;
      return e ? (e.getAttribute('aria-label') ?? e.labels?.[0]?.textContent ?? e.textContent ?? '') : '';
    });
    if (name.test(focused.trim())) {
      await page.keyboard.press(key);
      return;
    }
  }
  throw new Error(`the keyboard never reached ${name}`);
}

test('a19 a20 analyze, review, clean and restore with the keyboard alone', async ({ page }) => {
  await open(page, 'En', 'Light');
  await go(page, 'clean');
  await reach(page, /^Analyze$/);
  await expect(page.locator('main ul.ledger li').first()).toBeVisible();
  // Safe items come selected, the others do not; pick the folder of a project by hand.
  const modules = page.getByRole('checkbox', { name: /node_modules/ });
  await expect(modules).not.toBeChecked();
  await reach(page, /node_modules/, 'Space');
  await expect(modules).toBeChecked();
  await reach(page, /^Review plan$/);
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Held in quarantine');
  await accessible(page);
  await page.screenshot({ path: 'screenshots/plan.png' });
  await reach(page, /^Clean /);
  await expect(dialog).toContainText('Done');
  await reach(page, /^See history$/);
  await expect(page.locator('h1')).toHaveText('History');
  await page.screenshot({ path: 'screenshots/history-after.png' });
  await reach(page, /^Restore: .*node_modules$/);
  await expect(page.getByText(/restored/).first()).toBeVisible();
});

test('a details panel closes with Escape and gives the focus back', async ({ page }) => {
  await open(page, 'En', 'Dark');
  await go(page, 'clean');
  await fill(page, 'clean');
  const details = page.getByRole('button', { name: /^Details:/ }).first();
  await details.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog')).toBeVisible();
  await accessible(page);
  await page.screenshot({ path: 'screenshots/details.png' });
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(details).toBeFocused();
});
