import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 340, height: 560 } });

test("panel shows every control and applies changes", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("http://127.0.0.1:1420");
  for (const group of ["Performance mode", "GPU mode", "Refresh rate", "Battery charge limit", "Keyboard backlight"])
    await expect(page.getByRole("radiogroup", { name: group })).toBeVisible();
  const turbo = page.getByRole("radio", { name: "Turbo" });
  await turbo.click();
  await expect(turbo).toHaveAttribute("aria-checked", "true");
  await page.getByRole("radio", { name: "60 Hz" }).hover();
  await expect(page.locator("footer")).toContainText("saves battery");
  // Nothing overflows the panel.
  const fits = await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.querySelector("footer")!.getBoundingClientRect().bottom <= innerHeight);
  expect(fits).toBe(true);
  expect(errors).toEqual([]);
});

test("sensitive GPU switches ask first and can be cancelled", async ({ page }) => {
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("radio", { name: "Ultimate" }).click();
  const sheet = page.getByRole("alertdialog");
  await expect(sheet).toContainText("BitLocker");
  await sheet.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("radio", { name: "Standard" })).toHaveAttribute("aria-checked", "true");
  await page.getByRole("radio", { name: "Ultimate" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Switch" }).click();
  await expect(page.getByRole("button", { name: "Restart" })).toBeVisible();
});

test("details pane is optional extra information", async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 560 });
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("button", { name: "Show details" }).click();
  await expect(page.getByRole("complementary", { name: "Details" })).toContainText("CPU fan");
});

test("slow switches show progress and lock the row", async ({ page }) => {
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("radio", { name: "Eco" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Switch to Eco" }).click();
  await expect(page.locator("footer")).toContainText("Turning off the discrete GPU");
  await expect(page.getByRole("radiogroup", { name: "GPU mode" })).toHaveAttribute("aria-busy", "true");
  await expect(page.getByRole("radio", { name: "Ultimate" })).toBeDisabled();
  await expect(page.locator("footer")).toContainText("GPU mode changed", { timeout: 6000 });
  await expect(page.getByRole("radio", { name: "Eco" })).toHaveAttribute("aria-checked", "true");
});

test("charge limit row shows the current battery level", async ({ page }) => {
  await page.goto("http://127.0.0.1:1420");
  await expect(page.locator(".battery-now")).toContainText("80%");
  await expect(page.locator(".battery-now")).toHaveClass(/hold/);
  await expect(page.locator(".battery-now")).toContainText("On hold at 80%");
});

test("auto rules live in details and tag the panel rows", async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 500 });
  await page.goto("http://127.0.0.1:1420");
  await expect(page.getByRole("radiogroup", { name: "GPU mode" }).getByRole("radio")).toHaveCount(3);
  await page.getByRole("button", { name: "Show details" }).click();
  await page.getByRole("switch", { name: "Refresh rate follows power" }).click();
  await expect(page.locator(".auto-tag")).toHaveCount(1);
  await page.getByRole("switch", { name: "GPU off on battery" }).click();
  await expect(page.getByRole("alertdialog")).toContainText("asks each time");
  await page.getByRole("alertdialog").getByRole("button", { name: "Turn on" }).click();
  await expect(page.locator(".auto-tag")).toHaveCount(2);
});

test("fan curve: guardrail holds, apply asks first, panel shows tag", async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 500 });
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("button", { name: "Show details" }).click();
  const at70 = page.getByRole("slider", { name: "70 °C" });
  await at70.focus();
  for (let i = 0; i < 10; i++) await page.keyboard.press("PageDown");
  await expect(at70).toHaveAttribute("aria-valuenow", "15"); // factory Silent minimum
  await page.getByRole("slider", { name: "30 °C" }).focus();
  await page.keyboard.press("ArrowUp");
  await expect(page.locator(".fan-actions")).toContainText("Not applied yet");
  await page.locator(".fan-actions").getByRole("button", { name: "Apply" }).click();
  await expect(page.getByRole("alertdialog")).toContainText("processor slows itself down");
  await page.getByRole("alertdialog").getByRole("button", { name: "Apply" }).click();
  await expect(page.locator(".auto-tag", { hasText: "Custom fans" })).toBeVisible();
  await page.locator(".fan-actions").getByRole("button", { name: "Reset" }).click();
  await expect(page.locator(".auto-tag", { hasText: "Custom fans" })).toHaveCount(0);
});

test("keyboard lighting sheet applies effects live", async ({ page }) => {
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("button", { name: /Keyboard lighting: Static · White/ }).click();
  const sheet = page.getByRole("dialog", { name: "Keyboard lighting" });
  await sheet.getByRole("radio", { name: "Blue" }).click();
  await expect(sheet.getByRole("radio", { name: "Blue" })).toHaveAttribute("aria-checked", "true");
  await sheet.getByRole("radio", { name: "Rainbow" }).click();
  await expect(sheet.getByRole("radiogroup", { name: "Lighting colour" })).toHaveCount(0);
  await expect(sheet.getByRole("radiogroup", { name: "Lighting speed" })).toBeVisible();
  await sheet.getByRole("button", { name: "Done" }).click();
  await expect(page.getByRole("button", { name: "Keyboard lighting: Rainbow" })).toBeVisible();
});

test("power cap asks first and tags the mode; extras live in details", async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 500 });
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("button", { name: "Show details" }).click();
  const cap = page.getByRole("radiogroup", { name: "Sustained power cap" });
  await cap.getByRole("radio", { name: "35 W" }).click();
  await expect(page.getByRole("alertdialog")).toContainText("only ever lowers");
  await page.getByRole("alertdialog").getByRole("button", { name: "Cap power" }).click();
  await expect(page.locator(".auto-tag", { hasText: "35 W cap" })).toBeVisible();
  await cap.getByRole("radio", { name: "Off" }).click();
  await expect(page.locator(".auto-tag", { hasText: "W cap" })).toHaveCount(0);
  await expect(page.getByRole("switch", { name: "Microphone" })).toBeVisible();
  await expect(page.getByText("GU604VI.313")).toBeVisible();
  await expect(page.getByRole("button", { name: "Drivers" })).toBeVisible();
});

test("shared-key service is never stopped unasked; stop and restore live in details", async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 500 });
  await page.goto("http://127.0.0.1:1420");
  await page.waitForTimeout(1500);
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  await page.getByRole("button", { name: "Show details" }).click();
  await expect(page.getByText("Running · shares keys with Armourless")).toBeVisible();
  await page.locator(".svc", { hasText: "Hotkeys and optimization" }).getByRole("button", { name: "Stop" }).click();
  await expect(page.getByRole("alertdialog")).toContainText("touchpad toggle");
  await page.getByRole("alertdialog").getByRole("button", { name: "Stop it" }).click();
  await expect(page.getByText("Stopped by Armourless")).toBeVisible();
  await page.getByRole("button", { name: "Restore" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Restore" }).click();
  await expect(page.getByText("Running · shares keys with Armourless")).toBeVisible();
});

test.describe("website", () => {
  test.use({ viewport: { width: 1120, height: 760 } });
  test("independent website loads and answers release questions", async ({
  page,
}) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto("http://127.0.0.1:1421");
  await expect(
    page.getByRole("heading", { name: "Your laptop. In balance." }),
  ).toBeVisible();
  await page
    .getByText("Can I download a finished release?", { exact: true })
    .click();
  await expect(
    page.getByText(/Not yet. Armourless is in active development/),
  ).toBeVisible();
  expect(errors).toEqual([]);
});
});
