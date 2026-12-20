import { expect, test } from "@playwright/test";

test.use({ viewport: { width: 340, height: 560 } });

test("panel shows every control and applies changes", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("http://127.0.0.1:1420");
  for (const group of ["Fan mode", "GPU mode", "Refresh rate", "Battery charge limit", "Keyboard backlight"])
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

test("update requires confirmation and can be retried after failure", async ({ page }) => {
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback: () => {},
        invoke: async (cmd: string, args: { version?: string }) => {
          if (cmd === "get_state") return { driver: "Test device" };
          if (cmd === "check_update") return "0.2.0";
          if (cmd === "install_update") {
            sessionStorage.setItem("attempt", String(args.version));
            throw "Update failed. Try again.";
          }
        },
      },
    });
  });
  await page.goto("http://127.0.0.1:1420");
  const button = page.getByRole("button", { name: "Update", exact: true });
  await button.click();
  await expect(page.getByRole("alertdialog")).toContainText("0.2.0");
  await page.getByRole("button", { name: "Cancel" }).click();
  expect(await page.evaluate(() => sessionStorage.getItem("attempt"))).toBeNull();
  await button.click();
  await page.getByRole("button", { name: "Update and restart" }).click();
  await expect(page.locator("footer")).toContainText("Update failed");
  expect(await page.evaluate(() => sessionStorage.getItem("attempt"))).toBe("0.2.0");
  await expect(button).toBeEnabled();
});

test("power notifications center the source and changes on separate lines", async ({ page }) => {
  for (const message of ["Plugged in · Balanced", "On battery · Silent · 60 Hz", "Plugged in · Balanced · 240 Hz · GPU on"]) {
    await page.goto(`http://127.0.0.1:1420/?power:${encodeURIComponent(message)}:1#osd`);
    const status = page.getByRole("status");
    await expect(status.locator("strong")).toHaveCSS("text-align", "center");
    await expect(status.locator(".osd-changes")).toHaveText(message.split(" · ").slice(1).join(" · "));
    await expect(status.locator(".osd-changes")).toHaveCSS("display", "block");
    expect(await status.evaluate(el => el.scrollHeight <= el.clientHeight && el.scrollWidth <= el.clientWidth)).toBe(true);
  }
});

test("Run on startup defaults on and can be toggled", async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 560 });
  await page.goto("http://127.0.0.1:1420");
  await page.getByRole("button", { name: "Show details" }).click();
  const startup = page.getByRole("switch", { name: "Run on startup" });
  await expect(startup).toBeChecked();
  await startup.click();
  await expect(startup).not.toBeChecked();
  await startup.click();
  await expect(startup).toBeChecked();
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
  const site = "http://127.0.0.1:1421";
  test.use({ viewport: { width: 1280, height: 800 } });

  test("every page loads without errors and the nav reaches it", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto(site);
    await expect(page.getByRole("heading", { name: /Your laptop/ })).toBeVisible();
    const nav = page.getByRole("navigation");
    for (const [link, heading] of [
      ["Features", "Everything it does."],
      ["Lightweight", "Light enough to forget about."],
      ["Safety", "Careful by design."],
      ["Compatibility", "Built on a real laptop."],
      ["FAQ", "Questions, answered."],
    ]) {
      await page.evaluate(() => scrollTo(0, 0));
      await nav.getByRole("link", { name: link, exact: true }).click();
      await expect(page.getByRole("heading", { level: 1, name: heading })).toBeVisible();
    }
    await page.goto(`${site}/download`);
    await expect(page.getByRole("heading", { level: 1, name: "Download Armourless" })).toBeVisible();
    expect(errors).toEqual([]);
  });

  test("key demo shows the fan mode tile", async ({ page }) => {
    await page.goto(site);
    // Retry until the page has hydrated and listens for keys.
    await expect(async () => {
      await page.keyboard.press("5");
      await expect(page.getByRole("status")).toBeVisible({ timeout: 500 });
    }).toPass();
    await expect(page.getByRole("status")).toHaveAttribute("alt", /^Fan mode: /);
    await page.getByRole("button", { name: /^M3/ }).click();
    await expect(page.getByRole("status", { name: "Microphone off" })).toBeVisible();
  });

  test("download points at the release and the checksum copies", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await page.goto(`${site}/download`);
    await expect(page.getByRole("link", { name: "Download installer" })).toHaveAttribute(
      "href",
      "https://github.com/nithkidd/Armourless/releases/download/v0.1.1/Armourless_0.1.1_x64-setup.exe",
    );
    await page.getByRole("button", { name: "Copy checksum" }).click();
    await expect(page.getByRole("button", { name: "Copied" })).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
      "e7b982b7eaeae664c0c281fe4db2ed3256111d18740abd1e60bae5d872a269a4",
    );
  });
});
