// T3567: the tests that run in VS Code delete their folders without holding
// up the extension host: on Windows a folder that the host itself still has
// open could never be let go while `fs.rmSync` waited for it.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { test } from "node:test";
import { removeFolder } from "../test/folders";

test("T3567: no test in VS Code waits for a folder with the extension host held up", () => {
  const src = path.join(__dirname, "..", "..", "src");
  let used = 0;
  for (const folder of ["test", "test-standin"]) {
    for (const name of fs.readdirSync(path.join(src, folder)).filter((n) => n.endsWith(".ts"))) {
      const text = fs.readFileSync(path.join(src, folder, name), "utf8");
      assert.ok(!/rmSync\([^;]*recursive|rmdirSync\(/.test(text), `${folder}/${name}`);
      used += text.split("await removeFolder(").length - 1;
    }
  }
  assert.ok(used >= 50, String(used));
});

test("T3567: removeFolder takes the whole folder, and one that is gone is no error", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-folders-"));
  fs.mkdirSync(path.join(dir, "below"));
  fs.writeFileSync(path.join(dir, "below", "a.txt"), "a");
  await removeFolder(dir);
  assert.ok(!fs.existsSync(dir));
  await removeFolder(dir);
});
