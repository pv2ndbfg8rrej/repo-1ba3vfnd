import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const docsDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoDir = path.resolve(docsDir, "..");
const roots = [path.join(repoDir, "README.md"), docsDir];
const markdownFiles = [];
const errors = [];

function collect(entry) {
  const stat = fs.statSync(entry);
  if (stat.isDirectory()) {
    for (const child of fs.readdirSync(entry)) {
      if (child === "node_modules") {
        continue;
      }
      collect(path.join(entry, child));
    }
  } else if (entry.endsWith(".md")) {
    markdownFiles.push(entry);
  }
}

roots.forEach(collect);

for (const file of markdownFiles) {
  const content = fs.readFileSync(file, "utf8");
  for (const match of content.matchAll(/!?\[[^\]]*]\(([^)]+)\)/g)) {
    const target = match[1].trim().split(/\s+/)[0].replace(/^<|>$/g, "");
    if (
      target === "" ||
      target.startsWith("#") ||
      /^[a-z][a-z0-9+.-]*:/i.test(target)
    ) {
      continue;
    }
    const fileTarget = decodeURIComponent(target.split("#")[0]);
    if (!fs.existsSync(path.resolve(path.dirname(file), fileTarget))) {
      errors.push(`${path.relative(repoDir, file)}: missing link target ${target}`);
    }
  }
}

if (errors.length > 0) {
  console.error(errors.map((error) => `- ${error}`).join("\n"));
  process.exit(1);
}

console.log(`Validated links in ${markdownFiles.length} Markdown files.`);
