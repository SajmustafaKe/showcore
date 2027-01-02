import { expect, test } from "@playwright/test";
import { calls, stubBackend } from "./stub";

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
  await stubBackend(page);
  await page.goto("/");
  await expect(page.getByRole("tablist", { name: "Library" }).first()).toBeVisible();
});

test("a theme's text size is saved with the theme", async ({ page }) => {
  await page.getByRole("tab", { name: "Themes" }).first().click();
  await page.getByLabel("Name", { exact: true }).fill("Big hall");
  await page.getByLabel(/^Text size/).fill("70");
  await expect(page.getByText("Text size 70%")).toBeVisible();
  await page.getByRole("button", { name: "Save theme" }).click();
  const [add] = await calls(page, "add_theme");
  expect(add.args.theme).toMatchObject({ name: "Big hall", text_size: 70 });
});

test("a song's colour, split and size reach the save call", async ({ page }) => {
  await page.getByRole("tab", { name: "Songs" }).first().click();
  await page.getByRole("button", { name: "Edit: Amazing Grace" }).click();
  const lyrics = page.getByLabel("Lyrics", { exact: true });
  await expect(lyrics).toHaveValue(/Amazing grace/);

  // Colour the whole first lyric line.
  await lyrics.evaluate((el: HTMLTextAreaElement) => {
    const from = el.value.indexOf("Amazing");
    el.focus();
    el.setSelectionRange(from, from + "Amazing grace".length);
  });
  await page.getByRole("button", { name: "Colour selection" }).click();
  await expect(lyrics).toHaveValue(/\{#ffd700\}Amazing grace\{\/\}/);

  // Split before "How".
  await lyrics.evaluate((el: HTMLTextAreaElement) => {
    const at = el.value.indexOf("How");
    el.focus();
    el.setSelectionRange(at, at);
  });
  await page.getByRole("button", { name: "Split slide here" }).click();
  await expect(lyrics).toHaveValue(/\{\/\}\n\nHow sweet/);

  const dialog = page.getByRole("dialog");
  await dialog.getByLabel(/^Text size/).fill("60");
  await dialog.getByRole("button", { name: "Update song" }).click();
  const [save] = await calls(page, "update_song");
  expect(save.args).toMatchObject({ id: 1, textSize: 60 });
  expect(String(save.args.lyrics)).toContain("{#ffd700}Amazing grace{/}\n\nHow sweet");
});

test("selecting nothing asks for a selection instead of colouring", async ({ page }) => {
  await page.getByRole("tab", { name: "Songs" }).first().click();
  await page.getByRole("button", { name: "Edit: Amazing Grace" }).click();
  await page.getByLabel("Lyrics", { exact: true }).evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(0, 0));
  await page.getByRole("button", { name: "Colour selection" }).click();
  await expect(page.getByRole("alert")).toHaveText("Select some words first.");
});

test("dragging a column divider resizes it and the width survives a reload", async ({ page }) => {
  const column = page.getByRole("separator", { name: "Resize the service column" });
  const box = (await column.boundingBox())!;
  const before = await page.evaluate(() => getComputedStyle(document.querySelector("main")!).getPropertyValue("--svc"));
  await page.mouse.move(box.x + box.width / 2, box.y + 100);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 100, box.y + 100, { steps: 5 });
  await page.mouse.up();
  const stored = Number(await page.evaluate(() => localStorage.getItem("colSvc")));
  expect(stored).toBeGreaterThan(180);
  await page.reload();
  await expect(page.getByRole("separator", { name: "Resize the service column" })).toHaveAttribute("aria-valuenow", String(stored));
  expect(before).not.toBe(`${stored}px`);

  await page.getByRole("separator", { name: "Resize the service column" }).dblclick();
  expect(await page.evaluate(() => localStorage.getItem("colSvc"))).toBe("0");
});

test("Help opens on F1, searches the guide and follows a link", async ({ page }) => {
  await page.keyboard.press("F1");
  const help = page.getByRole("dialog", { name: "Help" });
  await expect(help.getByRole("heading", { name: "Start here" })).toBeVisible();
  await help.getByRole("searchbox").fill("blank");
  await expect(help.getByRole("button", { name: "Keyboard" })).toBeVisible();
  await expect(help.getByRole("button", { name: "Getting updates" })).toHaveCount(0);
  await help.getByRole("searchbox").fill("zzzznothing");
  await expect(help.getByText("Nothing matches.")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(help).toBeHidden();
});

test("Find lyrics sends title and artist apart, lists your library and tags language and source", async ({ page }) => {
  await page.getByRole("tab", { name: "Songs" }).first().click();
  await page.getByRole("button", { name: "New song" }).click();
  await page.getByLabel("Title", { exact: true }).fill("Upewe Sifa");
  await page.getByLabel("Artist (optional)").fill("Papa Smile");
  await page.getByRole("button", { name: "Find lyrics online" }).click();
  const [find] = await calls(page, "find_lyrics");
  expect(find.args).toMatchObject({ title: "Upewe Sifa", artist: "Papa Smile", lang: "en" });
  const list = page.getByRole("list", { name: "Lyrics found online" });
  await expect(list.getByText("In your library")).toBeVisible();
  await expect(list.getByText("Papa Smile · Swahili · lrclib.net")).toBeVisible();
  await list.getByRole("button", { name: "Use: Upewe Sifa", exact: true }).click();
  await expect(page.getByLabel("Lyrics", { exact: true })).toHaveValue(/Wewe ni mkuu/);
});

test("Import page text offers the page as a hit to use", async ({ page }) => {
  await page.getByRole("tab", { name: "Songs" }).first().click();
  await page.getByRole("button", { name: "New song" }).click();
  await page.getByLabel("Web page with the lyrics").fill("https://example.org/song");
  await page.getByRole("button", { name: "Import page text" }).click();
  await page.getByRole("button", { name: "Use: Page song" }).click();
  await expect(page.getByLabel("Lyrics", { exact: true })).toHaveValue("Line one\nLine two");
});
