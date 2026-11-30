const { chromium } = require(process.env.PLAYWRIGHT_PATH || "playwright-core");

async function main() {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN, channel: process.env.CHROME_BIN ? undefined : "chrome" });
  try {
    const page = await browser.newPage();
    await page.goto(process.argv[2]);
    await page.getByLabel("Catalog ID").fill("field-guide");
    await page.getByRole("button", { name: "Save bookmark" }).click();
    await page.getByText("Bookmark saved.", {exact:true}).waitFor();
    await page.reload();
    await page.getByRole("listitem").filter({ hasText: "Field Guide (field-guide)" }).waitFor();
  } finally {
    await browser.close();
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
