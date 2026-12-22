import { expect, test } from "@playwright/test";
const home="http://127.0.0.1:1420";
test("driver setup requires a separate confirmation and keeps preview local",async({page})=>{
 await page.setViewportSize({width:750,height:500});
 await page.goto(home);
 await page.getByRole("button",{name:"Updates 1"}).click();
 const pane=page.locator(".driver-setup");
 await pane.getByRole("button",{name:"Find drivers"}).click();
 const download=pane.getByRole("button",{name:"Download and install"});
 await download.click();await pane.getByRole("button",{name:"Cancel"}).click();
 await expect(download).toBeVisible();
 await download.click();await pane.getByRole("button",{name:"Confirm installation"}).click();
 await expect(pane.getByText(/No driver installed/)).toBeVisible();
});
