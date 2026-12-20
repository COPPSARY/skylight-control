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

test("auto rules: refresh follows power, GPU auto asks first", async ({ page }) => {
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("radiogroup", { name: "Refresh rate" }).getByRole("radio", { name: "Auto" }).click();
  await expect(page.getByRole("radio", { name: /Auto · 240/ })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByText("Plugged in", { exact: true })).toBeVisible();
  const gpu = page.getByRole("radiogroup", { name: "GPU mode" });
  await gpu.getByRole("radio", { name: "Auto" }).click();
  await expect(page.getByRole("alertdialog")).toContainText("asks each time");
  await page.getByRole("alertdialog").getByRole("button", { name: "Turn on Auto" }).click();
  await expect(gpu.getByRole("radio", { name: "Auto" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByText("On now")).toBeVisible();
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
