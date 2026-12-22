// Checks our written Circuit JSON with tscircuit's own published parser, `circuit-json`.
//
//   node check.mjs FILE_OR_DIR...
//
// Every element must parse. The parser drops a key it does not know without a word, so a key we
// misspell would vanish for a tscircuit user. We name those keys too, but they are no failure:
// tscircuit's own exports have some.
//
// Exit code: 0 when every file passes, 1 when one does not, 2 when there is nothing to check.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { basename, join } from "node:path";
import * as definitions from "circuit-json";

const SHOWN = 5;

/** The files named, and every .circuit.json inside a named directory. */
function files(names) {
  return names.flatMap((name) =>
    statSync(name).isDirectory()
      ? readdirSync(name)
          .filter((f) => f.endsWith(".circuit.json"))
          .sort()
          .map((f) => join(name, f))
      : [name],
  );
}

/** The paths that are in the written value and not in the parsed one. */
function lost(written, parsed, path = "") {
  if (written === null || typeof written !== "object") return [];
  if (parsed === null || typeof parsed !== "object") return [path || "(all)"];
  return Object.entries(written).flatMap(([key, value]) => {
    const at = path ? `${path}.${key}` : key;
    return key in parsed ? lost(value, parsed[key], at) : [at];
  });
}

/** Why the parser refuses an element: the definition named after its type says it best. */
function refusal(element, error) {
  const own = definitions[element?.type];
  const result = own?.safeParse?.(element);
  const issues = (result && !result.success ? result.error : error).issues;
  return issues
    .slice(0, 3)
    .map((i) => `${i.path.join(".") || "(element)"}: ${i.message}`)
    .join("; ");
}

function check(file) {
  const refused = new Map();
  const ignored = new Map();
  const add = (list, what) => list.set(what, (list.get(what) ?? 0) + 1);
  const elements = JSON.parse(readFileSync(file, "utf8"));
  if (!Array.isArray(elements)) {
    add(refused, "not a list of elements");
    return { count: 0, refused, ignored };
  }
  for (const element of elements) {
    const type = element?.type ?? "(no type)";
    const result = definitions.any_circuit_element.safeParse(element);
    if (!result.success) {
      add(refused, `${type}: ${refusal(element, result.error)}`);
      continue;
    }
    for (const key of lost(element, result.data)) {
      add(ignored, `${type}.${key.replace(/\b\d+\b/g, "N")}`);
    }
  }
  return { count: elements.length, refused, ignored };
}

/** The first few entries, with how often each occurred. */
function listed(entries) {
  const rows = [...entries].map(([what, times]) => (times > 1 ? `${what} (${times} times)` : what));
  const more = rows.length > SHOWN ? `; and ${rows.length - SHOWN} more kinds` : "";
  return `${rows.slice(0, SHOWN).join("; ")}${more}`;
}

const found = files(process.argv.slice(2));
if (found.length === 0) {
  console.error("no Circuit JSON file to check");
  process.exit(2);
}
let failed = 0;
console.log("| Circuit JSON | elements | tscircuit's parser |\n|---|---|---|");
for (const file of found) {
  const { count, refused, ignored } = check(file);
  if (refused.size > 0) failed += 1;
  let cell = refused.size ? `wrong: ${listed(refused)}` : "right";
  if (ignored.size) cell += `; keys the parser does not know: ${listed(ignored)}`;
  console.log(`| ${basename(file)} | ${count} | ${cell.replaceAll("|", "\\|")} |`);
}
console.log(`\n${found.length - failed} of ${found.length} files pass.`);
process.exit(failed ? 1 : 0);
