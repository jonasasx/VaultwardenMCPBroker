import { expect, test, type Page } from '@playwright/test';

// UI-kit gates on the /kit showcase (pages/KitPage.tsx). They run in the light and dark projects (colorScheme).
// The preview has no api: /api/me is answered by a stub.
async function signedIn(page: Page) {
  await page.route('**/api/me', (route) => route.fulfill({ json: { uid: 'user', name: 'Test User', email: null, groups: [] } }));
}

test('the theme is applied, no horizontal scroll at 360 px', async ({ page }, info) => {
  await signedIn(page);
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto('/kit');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.classList.contains('dark'))).toBe(info.project.name === 'dark');
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
});

// Control contract: a field, a select and a button in one row have the same height and font.
// If they drift apart, fix control.ts / button.tsx, not a single instance.
test('field, select and button have the same height and font', async ({ page }) => {
  await signedIn(page);
  await page.goto('/kit');
  const row = page.getByTestId('kit-controls');
  await expect(row).toBeVisible();
  const styles = await row.evaluate((el) =>
    // Base UI puts a hidden form input next to the list: only the visible kit controls are measured.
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
