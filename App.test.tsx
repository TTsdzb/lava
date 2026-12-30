import { open, test } from "nsh/test";

test("Lava offers only vault selection on first launch", async () => {
  const app = await open(".");
  await app.waitFor("欢迎使用 Lava");
  await app.waitFor("role:button[打开知识库]");
  if (app.count("id:welcome >> role:button") !== 1) {
    throw new Error("Expected a single welcome action");
  }
  for (const selector of ["role:button[新建笔记]", "id:appearance", "role:radio"]) {
    if (app.shows(selector)) {
      throw new Error(`Unexpected first-launch control ${selector}`);
    }
  }
});
