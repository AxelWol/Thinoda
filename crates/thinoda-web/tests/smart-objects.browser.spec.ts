import { expect, test } from "@playwright/test";
import { frames, saveAs, zipEntry } from "./board-browser-helpers";

test.use({
    viewport: { width: 1280, height: 800 },
    deviceScaleFactor: 1,
    serviceWorkers: "block",
    screenshot: "only-on-failure",
});
test.setTimeout(180_000);

test("user can insert and save an editable Smart Object on a board", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", error => errors.push(error.message));
    await page.goto(process.env.THINODA_WEB_URL ?? "http://127.0.0.1:8080/");
    await expect(page.locator("#loading")).toBeHidden({ timeout: 120_000 });
    const canvas = page.locator("#thinoda_canvas");
    await canvas.click({ position: { x: 115, y: 550 } });
    await frames(page);
    await canvas.click({ position: { x: 60, y: 730 } });
    await frames(page);
    await canvas.click({ position: { x: 30, y: 410 } });
    await frames(page);
    await canvas.click({ position: { x: 75, y: 480 } });
    await frames(page);

    const saved = await saveAs(page, "smart-object.browser.thinoda");
    const manifest = JSON.parse(zipEntry(saved, "manifest.json").toString("utf8")) as {
        version: number;
    };
    const workbook = JSON.parse(zipEntry(saved, "content.json").toString("utf8")) as {
        active_sheet: number;
        sheets: {
            canvas: { objects: { smart?: { table: number; view: { definition: string } } }[] };
            data_tables: Record<string, unknown>;
        }[];
    };
    const sheet = workbook.sheets[workbook.active_sheet];
    const object = sheet.canvas.objects.find(candidate => candidate.smart);
    expect(manifest.version).toBe(57);
    expect(object?.smart?.view.definition).toMatch(/^chart\./);
    expect(sheet.data_tables[String(object?.smart?.table)]).toBeDefined();
    expect(errors).toEqual([]);
});
