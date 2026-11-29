/**
 * Records the expected story strings with SillyTavern's own renderer, so the
 * Rust goldens come from real Handlebars rather than from this crate.
 *
 * It mirrors `renderStoryString` in SillyTavern's
 * `public/scripts/power-user.js`: the `trim` and `helperMissing` helpers of
 * `public/scripts/macros.js`, `Handlebars.compile(template, {noEscape: true})`,
 * the `{{trim}}` removal, the leading-newline strip, and the trailing newline
 * for a story string at the top of the context with instruct mode off.
 *
 * Handlebars is resolved from the working directory, not from this folder, so
 * that re-recording installs nothing into the repository:
 *
 *   mkdir /tmp/record && cd /tmp/record && npm i handlebars@4.7.9
 *   node <repo>/tests/prompt/context/golden/record.mjs <SillyTavern preset folder>
 *
 * With no folder it records the templates in this folder only.
 */
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const Handlebars = createRequire(join(process.cwd(), 'record.mjs'))('handlebars');
const here = dirname(fileURLToPath(import.meta.url));
const shipped = process.argv[2];

const handlebars = Handlebars.create();
handlebars.registerHelper('trim', () => '{{trim}}');
handlebars.registerHelper('helperMissing', function () {
    const options = arguments[arguments.length - 1];
    return `{{${options.name}}}`;
});

function render(template, params) {
    let output = handlebars.compile(template, { noEscape: true })(params);
    output = output.replace(/(?:\r?\n)*{{trim}}(?:\r?\n)*/gi, '');
    output = output.replace(/^\n+/, '');
    if (output.length > 0 && !output.endsWith('\n')) {
        output += '\n';
    }
    return output;
}

const templates = [['custom', readFileSync(join(here, 'custom.hbs'), 'utf8')]];
if (shipped) {
    for (const name of ['Default', 'OldDefault', 'simple-proxy-for-tavern']) {
        const preset = JSON.parse(readFileSync(join(shipped, `${name}.json`), 'utf8'));
        templates.push([name, preset.story_string]);
    }
}

for (const fields of ['full', 'empty']) {
    const params = JSON.parse(readFileSync(join(here, `params-${fields}.json`), 'utf8'));
    for (const [name, template] of templates) {
        const path = join(here, `${name}-${fields}.txt`);
        writeFileSync(path, render(template, params), 'utf8');
        console.log(`${name}-${fields}.txt`);
    }
}

if (shipped) {
    const params = JSON.parse(readFileSync(join(here, 'params-full.json'), 'utf8'));
    const every = {};
    for (const file of readdirSync(shipped).sort()) {
        const preset = JSON.parse(readFileSync(join(shipped, file), 'utf8'));
        every[file] = render(preset.story_string, params);
    }
    writeFileSync(join(here, 'shipped.json'), `${JSON.stringify(every, null, 4)}\n`, 'utf8');
    console.log(`shipped.json: ${Object.keys(every).length} presets`);
}

const cases = JSON.parse(readFileSync(join(here, 'cases.json'), 'utf8'));
const recorded = cases.map((one) => ({
    ...one,
    expected: handlebars.compile(one.template, { noEscape: true })(one.params),
}));
writeFileSync(join(here, 'semantics.json'), `${JSON.stringify(recorded, null, 4)}\n`, 'utf8');
console.log(`semantics.json: ${recorded.length} cases`);
