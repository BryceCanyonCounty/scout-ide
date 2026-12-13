import { expect, test } from '@playwright/test';

test('editor history survives tab changes and reverting in the diff', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button',{name:'Practice with Lua'}).click();
  const editor = page.locator('.cm-content').first();
  await expect(editor).toBeVisible();
  await editor.focus();
  await page.keyboard.press('Control+Home');
  await page.keyboard.type('local keep = true ');
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.getByRole('tab', { name: /welcome.lua/ }).click();
  await editor.focus();
  await page.keyboard.press('Control+z');
  await expect(editor).not.toContainText('local keep');
  await page.keyboard.press('Control+y');
  await expect(editor).toContainText('local keep');
  await page.getByRole('button', { name: 'Changes', exact: true }).click();
  await page.getByRole('button', { name: 'Revert Changes' }).click();
  await expect(editor).not.toContainText('local keep');
  await editor.focus();
  await page.keyboard.press('Control+z');
  await expect(editor).toContainText('local keep');
});
