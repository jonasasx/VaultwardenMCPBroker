import { expect, test, type Page } from '@playwright/test';

// Гейты UI-kit на витрине /kit (pages/KitPage.tsx). Гоняются в проектах light и dark (colorScheme).
// В preview нет api: /api/me отвечает заглушка.
async function signedIn(page: Page) {
  await page.route('**/api/me', (route) => route.fulfill({ json: { uid: 'user', name: 'Test User', email: null, groups: [] } }));
}

test('тема применена, на 360 px нет горизонтального скролла', async ({ page }, info) => {
  await signedIn(page);
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto('/kit');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.classList.contains('dark'))).toBe(info.project.name === 'dark');
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});

// Контракт контролов: поле, выбор и кнопка в одном ряду — одной высоты и шрифта.
// Разъехались — чинить control.ts / button.tsx, а не отдельный экземпляр.
test('поле, выбор и кнопка одной высоты и шрифта', async ({ page }) => {
  await signedIn(page);
  await page.goto('/kit');
  const row = page.getByTestId('kit-controls');
  await expect(row).toBeVisible();
  const styles = await row.evaluate((el) =>
    // Base UI кладёт рядом со списком скрытый input формы — меряются только видимые контролы кита.
    Array.from(el.querySelectorAll('[data-slot="input"], [data-slot="select-trigger"], [data-slot="button"]')).map((c) => {
      const s = getComputedStyle(c);
      return { tag: c.tagName, height: c.getBoundingClientRect().height, font: `${s.fontSize} ${s.fontFamily}` };
    }),
  );
  expect(styles).toHaveLength(3);
  for (const s of styles) {
    expect(s.height, s.tag).toBe(styles[0].height);
    expect(s.font, s.tag).toBe(styles[0].font);
  }
});
