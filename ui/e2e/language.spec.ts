import { expect, test, type Page } from '@playwright/test';
import { addApproval, mockState, noHorizontalScroll, openWindow, scenario, visibleText } from './helpers';

// The interface language: English by default (the browser locale is en-US), the choice in Settings > Language,
// persistence through the daemon setting `language`, and a layout check for the scripts that need more care
// (CJK, Thai) and for German, whose words are long.

const EN_NAV = ['Home', 'Activity log', 'Permissions', 'Settings'];

async function navTexts(page: Page): Promise<string[]> {
  return page.locator('nav[data-site-nav] a').allInnerTexts().then((all) => all.map((s) => s.replace(/\s+/g, ' ').trim()));
}

/** Buttons, links and tabs whose text does not fit into the box (scrollWidth > clientWidth + 1). */
async function overflowingControls(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const bad: string[] = [];
    for (const el of Array.from(document.querySelectorAll<HTMLElement>('button, [role="button"], nav a, a[class*="touch-target"], label[class*="touch-target"]'))) {
      if (!el.offsetParent && getComputedStyle(el).position !== 'fixed') continue;
      if (el.scrollWidth > el.clientWidth + 1) bad.push(`${el.tagName.toLowerCase()} "${(el.textContent ?? '').trim().slice(0, 40)}" ${el.scrollWidth}>${el.clientWidth}`);
    }
    return bad;
  });
}

test.describe('English by default', () => {
  test('the window is English with the locale en-US: html lang, navigation, headings, the picker on "System default"', async ({ page, request }) => {
    await scenario(request, {});
    await openWindow(page);
    await expect(page.getByRole('heading', { name: 'Home', level: 1 })).toBeAttached();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    expect(await page.evaluate(() => navigator.languages[0])).toBe('en-US');
    expect(await navTexts(page)).toEqual(EN_NAV);
    await expect(page.getByText('Nothing is waiting for an answer')).toBeVisible();

    // no Russian leaks into the English window (the language names in the picker are the only native names)
    expect(await visibleText(page)).not.toMatch(/[А-Яа-яЁё]/);

    await page.getByRole('link', { name: 'Settings' }).click();
    await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeAttached();
    const picker = page.getByTestId('language-picker');
    await expect(picker.getByRole('radio', { name: /System default/ })).toBeChecked();
    await expect(picker).toContainText('now English');
    // every language is offered under its own name
    for (const name of ['English', 'Русский', '简体中文', 'Español', 'Português (Brasil)', 'Deutsch', 'Français', '日本語', '한국어', 'ไทย']) {
      await expect(picker.getByRole('radio', { name, exact: true })).toBeVisible();
    }
    expect((await mockState(request)).settings.language).toBe('auto');
  });

  test('"System default" follows the browser language: de-DE gives a German window (html lang, picker note)', async ({ browser, request }) => {
    const context = await browser.newContext({ locale: 'de-DE', baseURL: 'http://127.0.0.1:4781' });
    const page = await context.newPage();
    try {
      await scenario(request, {});
      await openWindow(page, '', '/settings');
      await expect(page.locator('html')).toHaveAttribute('lang', 'de');
      const picker = page.getByTestId('language-picker');
      // the first option is "System default" (its name is translated, so it is found by position)
      await expect(picker.getByRole('radio').first()).toBeChecked();
      await expect(picker).toContainText('Deutsch');
    } finally {
      await context.close();
    }
  });
});

test.describe('choosing a language', () => {
  test('Deutsch in Settings > Language switches the window and the choice survives a reload (kept in the daemon, not in the tab)', async ({ page, request }) => {
    await scenario(request, {});
    await openWindow(page, '', '/settings');
    const picker = page.getByTestId('language-picker');
    await expect(picker.getByRole('radio', { name: /System default/ })).toBeChecked();
    const english = await navTexts(page);
    expect(english).toEqual(EN_NAV);

    // click, not check(): the radio becomes checked once the dictionary of the language is loaded and saved, and check() asserts the state at once
    await picker.getByRole('radio', { name: 'Deutsch' }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'de');
    await expect(picker.getByRole('radio', { name: 'Deutsch' })).toBeChecked();
    // the window text really changed (it is not the English fallback of an empty dictionary)
    await expect.poll(async () => (await navTexts(page)).join('|')).not.toBe(english.join('|'));
    await expect(page.getByRole('heading', { level: 1 })).not.toHaveText('Settings');

    // the daemon keeps the choice
    await expect.poll(async () => (await mockState(request)).settings.language).toBe('de');
    const put = (await mockState(request)).calls.filter((c) => c.method === 'PUT' && c.path === '/api/settings');
    expect(put.at(-1)?.body).toEqual({ language: 'de' });

    // reload with a fresh sign-in link and without the cache of the tab: the language comes from the daemon status
    await request.post('/__mock/token', { data: {} });
    await page.evaluate(() => localStorage.clear());
    await openWindow(page, '', '/settings');
    await expect(page.locator('html')).toHaveAttribute('lang', 'de');
    await expect(page.getByTestId('language-picker').getByRole('radio', { name: 'Deutsch' })).toBeChecked();
    expect((await navTexts(page)).join('|')).not.toBe(english.join('|'));

    // and back to the system language
    await page.getByTestId('language-picker').getByRole('radio').first().click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect.poll(async () => (await mockState(request)).settings.language).toBe('auto');
    expect(await navTexts(page)).toEqual(EN_NAV);
  });

  test('a refused save returns the previous language and shows the error', async ({ page, request }) => {
    await scenario(request, {});
    await openWindow(page, '', '/settings');
    const picker = page.getByTestId('language-picker');
    await expect(picker.getByRole('radio', { name: /System default/ })).toBeChecked();
    // the mock refuses the next save of settings
    await request.post('/__mock/set', { data: { failNext: [{ path: '/api/settings', method: 'PUT', status: 400, code: 'invalid_field', message: 'The language is not supported', field: 'language' }] } });
    // click, not check(): the choice is rolled back, so the box ends up unchecked again
    await picker.getByRole('radio', { name: '日本語' }).click();
    await expect(page.getByText('The language is not supported')).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(picker.getByRole('radio', { name: /System default/ })).toBeChecked();
    expect((await mockState(request)).settings.language).toBe('auto');
  });
});

// The dictionaries of these languages are translated separately: until a dictionary lands the window falls back to
// English, so the checks of "the text differs" fail only then. The layout checks hold in both cases.
const SCRIPTS = [
  { id: 'ja', name: '日本語' },
  { id: 'zh-CN', name: '简体中文' },
  { id: 'th', name: 'ไทย' },
  { id: 'de', name: 'Deutsch' },
] as const;
const WIDTHS = [
  { label: 'desktop', width: 1280, height: 800 },
  { label: '390 px', width: 390, height: 844 },
] as const;
const PAGES = [
  { name: 'home', path: '/' },
  { name: 'settings', path: '/settings' },
  { name: 'permissions', path: '/permissions' },
];
const DECISIONS = [
  { id: 'a1', client: 'claude-code', item: 'Tracker example', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-12T18:10:07Z' },
  { id: 'a2', client: 'codex', item: 'Deploy', scope: 'exec', decision: 'allow_always', created: '2026-12-11T09:30:00Z' },
];

for (const lang of SCRIPTS) {
  test.describe(`language ${lang.id}`, () => {
    test(`${lang.name}: html lang, the picker value and translated navigation and headings (not the English fallback)`, async ({ page, request }) => {
      await scenario(request, { settings: { language: lang.id }, decisions: DECISIONS });
      await openWindow(page, '', '/settings');
      await expect(page.locator('html')).toHaveAttribute('lang', lang.id);
      const picker = page.getByTestId('language-picker');
      await expect(picker.getByRole('radio', { name: lang.name, exact: true })).toBeChecked();
      // the language name itself is marked with its own language
      await expect(picker.locator(`span[lang="${lang.id}"]`)).toHaveText(lang.name);

      const nav = await navTexts(page);
      expect(nav).toHaveLength(4);
      expect(nav.join('|'), `the navigation is still English in ${lang.id}: the dictionary is empty or not translated`).not.toBe(EN_NAV.join('|'));
      expect(nav.filter((label, i) => label !== EN_NAV[i]).length, `most navigation labels differ from English in ${lang.id}`).toBeGreaterThanOrEqual(3);
      await expect(page.getByRole('heading', { level: 1 })).not.toHaveText('Settings');

      // the other pages are translated as well
      for (const [path, english] of [['/permissions', 'Permissions'], ['/log', 'Activity log']] as const) {
        await page.getByRole('navigation').getByRole('link').nth(path === '/log' ? 1 : 2).click();
        await expect(page).toHaveURL(new RegExp(`${path}$`));
        await expect(page.getByRole('heading', { level: 1 })).not.toHaveText(english);
        await expect(page.locator('html')).toHaveAttribute('lang', lang.id);
      }
    });

    for (const w of WIDTHS) {
      test(`${lang.name} at ${w.label}: no horizontal scroll, headings render, no button or tab text overflows (home, settings, permissions)`, async ({ page, request }) => {
        await page.setViewportSize({ width: w.width, height: w.height });
        const overflows: string[] = [];
        for (const pg of PAGES) {
          await scenario(request, { settings: { language: lang.id }, audit: [], decisions: DECISIONS });
          if (pg.name === 'home') {
            await addApproval(request, { timeoutSec: 290 });
            await addApproval(request, { client: 'claude-code', agent: null, item: 'Git token', action: 'exec', host: '', scope: 'exec', command_preview: 'curl https://git.example.test/api/v4/projects', timeoutSec: 290 });
          }
          await request.post('/__mock/token', { data: {} });
          await openWindow(page, '', pg.path);
          await expect(page.locator('html')).toHaveAttribute('lang', lang.id);
          const h1 = page.getByRole('heading', { level: 1 }).first();
          await expect(h1).toBeAttached();
          expect((await h1.innerText()).trim().length, `${pg.name}: the page heading is empty`).toBeGreaterThan(0);
          if (pg.name === 'home') await expect(page.getByTestId('approval-card').first()).toBeVisible();
          if (pg.name === 'permissions') await expect(page.getByRole('heading', { level: 1 })).not.toHaveText('Permissions');
          if (pg.name === 'settings') await expect(page.getByTestId('language-picker')).toBeVisible();
          await page.waitForTimeout(150);
          await noHorizontalScroll(page);
          for (const o of await overflowingControls(page)) overflows.push(`${pg.name}: ${o}`);
        }
        // all pages are checked first, so that one report lists every control whose text does not fit
        expect(overflows, `controls whose text overflows in ${lang.id} at ${w.label}`).toEqual([]);
      });
    }
  });
}
