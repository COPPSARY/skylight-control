import { expect, test } from "@playwright/test";

test("app boots without runtime errors and both layouts remain usable", async ({
  page,
}) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto("http://127.0.0.1:1420");
  await expect(page.getByRole("heading", { name: "Overview" })).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Quiet", exact: true }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Full", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Light", exact: true }),
  ).toHaveCount(0);
  await page.getByRole("button", { name: "Reduced", exact: true }).click();
  await page.reload();
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Reduced", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await page
    .getByRole("button", { name: "Open compact panel", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: "Quick controls" }),
  ).toBeVisible();
  await page
    .getByRole("button", { name: "Open full dashboard", exact: true })
    .click();
  await expect(
    page.getByRole("navigation", { name: "Main navigation" }),
  ).toBeVisible();
  expect(errors).toEqual([]);
});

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

test("compact panel keeps scroll inside its content", async ({
  page,
}, info) => {
  await page.setViewportSize({ width: 380, height: 620 });
  await page.goto("http://127.0.0.1:1420");
  await page
    .getByRole("button", { name: "Open compact panel", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: "Quick controls" }),
  ).toBeVisible();
  const sizes = await page.evaluate(() => {
    const main = document.querySelector("main")!;
    return {
      pageWidth: document.documentElement.scrollWidth,
      viewport: innerWidth,
      mainWidth: main.scrollWidth,
      mainClient: main.clientWidth,
      bodyOverflow: getComputedStyle(document.body).overflow,
      mainOverflow: getComputedStyle(main).overflowY,
    };
  });
  expect(sizes.pageWidth).toBeLessThanOrEqual(sizes.viewport);
  expect(sizes.mainWidth).toBeLessThanOrEqual(sizes.mainClient);
  expect(sizes.bodyOverflow).toBe("hidden");
  expect(sizes.mainOverflow).toBe("auto");
  await page.screenshot({ path: info.outputPath("compact.png") });
});
