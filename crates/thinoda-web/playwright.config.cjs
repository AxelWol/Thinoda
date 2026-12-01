"use strict";

const { defineConfig } = require("@playwright/test");

module.exports = defineConfig({
    testDir: "./tests",
    testMatch: [
        "board-card-format.browser.spec.ts",
        "board-clipboard.browser.spec.ts",
        "board-export.browser.spec.ts",
        "board-minimap.browser.spec.ts",
        "board-pptx.browser.spec.ts",
        "board-toolbar.browser.spec.ts",
        "board-workflows.browser.spec.ts",
        "browser-storage-migration.browser.spec.ts",
        "drawio-background.browser.spec.ts",
        "drawio-connector-modifiers.browser.spec.ts",
        "drawio-grid.browser.spec.ts",
        "drawio-html.browser.spec.ts",
        "drawio-link.browser.spec.ts",
        "drawio-rounded-rectangle.browser.spec.ts",
        "image-card.browser.spec.ts",
        "language.browser.spec.ts",
        "partial-rectangle.browser.spec.ts",
        "recovery-legacy-lock.browser.spec.ts",
        "sankey.browser.spec.ts",
        "smart-objects.browser.spec.ts",
        "startup.browser.spec.ts",
        "startup-service-worker.browser.spec.ts",
    ],
    workers: 1,
    reporter: "line",
    use: {
        browserName: "chromium",
        headless: true,
        locale: "en-US",
        trace: "retain-on-failure",
        launchOptions: {
            executablePath: process.env.THINODA_BROWSER_EXECUTABLE || undefined,
            args: ["--enable-unsafe-swiftshader", "--force-device-scale-factor=1"],
        },
    },
    webServer: process.env.THINODA_WEB_URL ? undefined : {
        command: `${process.platform === "win32" ? "python" : "python3"} tests/serve-browser-tests.py`,
        url: "http://127.0.0.1:8080/",
        reuseExistingServer: false,
        timeout: 30_000,
    },
});
