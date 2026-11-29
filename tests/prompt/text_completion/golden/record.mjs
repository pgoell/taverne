/**
 * Records the expected text completion prompts by running SillyTavern itself:
 * its server, its page in a headless Chromium, and its own `Generate`, against
 * a fake text completion backend that writes down the request it is sent.
 *
 * Each folder here is one fixture. Its `patch.json` is merged over the
 * settings SillyTavern ships (`default/content/settings.json`), its
 * `card.json` becomes the character's PNG card, its `chat.jsonl` the chat the
 * card opens, and its `world.json`, when there is one, the lorebook
 * `patch.json` selects. The recorder writes, per case `patch.json` lists:
 *
 * - `settings.json`: the merged settings, which the Rust test reads;
 * - `<case>.txt`: the `prompt` SillyTavern sent;
 * - `<case>.stops.json`: the `stopping_strings` it sent;
 * - `<case>.reply.txt`: what its `cleanUpMessage` made of the fake reply.
 *
 * Playwright is resolved from the working directory, so re-recording installs
 * nothing into the repository:
 *
 *   git clone --depth 1 --branch 1.19.0 https://github.com/SillyTavern/SillyTavern st
 *   (cd st && npm ci)
 *   node <repo>/tests/prompt/text_completion/golden/record.mjs st
 */
import { spawn } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync, existsSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(join(process.cwd(), 'record.mjs'));
const { chromium } = require('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const st = resolve(process.argv[2] ?? 'st');
const { write } = await import(join(st, 'src/character-card-parser.js'));

const ST_PORT = 8123;
const BACKEND_PORT = 5123;

function merge(base, patch) {
    for (const [key, value] of Object.entries(patch)) {
        if (value && typeof value === 'object' && !Array.isArray(value) && base[key] && typeof base[key] === 'object') {
            merge(base[key], value);
        } else {
            base[key] = value;
        }
    }
    return base;
}

let pending = null;
let reply = '';
const backend = createServer((request, response) => {
    let body = '';
    request.on('data', (chunk) => { body += chunk; });
    request.on('end', () => {
        response.setHeader('Content-Type', 'application/json');
        if (request.url.endsWith('/v1/models')) {
            response.end(JSON.stringify({ data: [{ id: 'fake-model' }] }));
        } else if (request.url.endsWith('/v1/completions')) {
            const sent = JSON.parse(body);
            response.end(JSON.stringify({ choices: [{ text: reply, index: 0, finish_reason: 'stop' }] }));
            pending?.(sent);
        } else {
            response.statusCode = 404;
            response.end('{}');
        }
    });
});
await new Promise((done) => backend.listen(BACKEND_PORT, '127.0.0.1', done));

async function startServer(dataRoot) {
    const server = spawn('node', ['server.js', '--port', String(ST_PORT), '--dataRoot', dataRoot, '--browserLaunchEnabled', 'false'], { cwd: st, stdio: ['ignore', 'pipe', 'pipe'] });
    await new Promise((done, fail) => {
        const timer = setTimeout(() => fail(new Error('SillyTavern did not start')), 60000);
        server.stdout.on('data', (chunk) => {
            if (String(chunk).includes('to open SillyTavern')) {
                clearTimeout(timer);
                done();
            }
        });
    });
    return server;
}

function prepare(fixture) {
    const folder = join(here, fixture);
    const patch = JSON.parse(readFileSync(join(folder, 'patch.json'), 'utf8'));
    const settings = merge(JSON.parse(readFileSync(join(st, 'default/content/settings.json'), 'utf8')), patch.settings);
    writeFileSync(join(folder, 'settings.json'), `${JSON.stringify(settings, null, 4)}\n`, 'utf8');

    const root = mkdtempSync(join(tmpdir(), 'taverne-golden-'));
    const user = join(root, 'default-user');
    for (const sub of ['characters', 'chats', 'worlds', 'User Avatars']) {
        mkdirSync(join(user, sub), { recursive: true });
    }
    writeFileSync(join(user, 'settings.json'), JSON.stringify(settings, null, 4), 'utf8');
    const card = JSON.parse(readFileSync(join(folder, 'card.json'), 'utf8'));
    const picture = readFileSync(join(st, 'public/img/ai4.png'));
    const avatar = `${card.name}.png`;
    writeFileSync(join(user, 'characters', avatar), write(picture, JSON.stringify(card)));
    copyFileSync(join(st, 'public/img/ai4.png'), join(user, 'User Avatars', settings.user_avatar));
    mkdirSync(join(user, 'chats', card.name), { recursive: true });
    copyFileSync(join(folder, 'chat.jsonl'), join(user, 'chats', card.name, `${card.chat}.jsonl`));
    if (existsSync(join(folder, 'world.json'))) {
        copyFileSync(join(folder, 'world.json'), join(user, 'worlds', `${patch.world}.json`));
    }
    return { folder, patch, root, avatar };
}

async function record(fixture, browser) {
    const { patch } = prepare(fixture);
    for (const one of patch.cases) {
        const { folder, root, avatar } = prepare(fixture);
        const server = await startServer(root);
        try {
            const page = await browser.newPage();
            page.on('pageerror', (error) => console.error(`  page: ${error.message}`));
            if (process.env.DEBUG) page.on('console', (message) => console.error(`  console: ${message.text()}`));
            await page.goto(`http://127.0.0.1:${ST_PORT}/`);
            await page.waitForFunction(() => window.SillyTavern?.getContext?.().characters?.length > 0, null, { timeout: 60000 });
            await page.evaluate(async (wanted) => {
                const context = window.SillyTavern.getContext();
                const index = context.characters.findIndex((one) => one.avatar === wanted);
                await context.selectCharacterById(index);
            }, avatar);
            await page.waitForFunction(() => window.SillyTavern.getContext().chat.length > 0, null, { timeout: 30000 });
            await page.waitForTimeout(1000);
            await page.evaluate(() => {
                const note = window.SillyTavern.getContext().chatMetadata.note_prompt ?? '';
                window.jQuery('#extension_floating_prompt').val(note).trigger('input');
            });
            await page.evaluate(() => window.jQuery('#api_button_textgenerationwebui').trigger('click'));
            await page.waitForFunction(() => window.SillyTavern.getContext().onlineStatus !== 'no_connection', null, { timeout: 30000 });

            reply = one.reply ?? '';
            const sent = new Promise((done) => { pending = done; });
            await page.evaluate((type) => { window.SillyTavern.getContext().generate(type); }, one.type);
            const body = await sent;
            await page.waitForFunction(() => !window.SillyTavern.getContext().streamingProcessor && document.querySelector('#send_but')?.offsetParent !== null, null, { timeout: 30000 }).catch(() => {});
            await page.waitForTimeout(1500);
            const cleaned = await page.evaluate((type) => {
                const context = window.SillyTavern.getContext();
                if (type === 'impersonate') {
                    return String(document.querySelector('#send_textarea').value);
                }
                return context.chat[context.chat.length - 1].mes;
            }, one.type);

            writeFileSync(join(folder, `${one.name}.txt`), body.prompt, 'utf8');
            writeFileSync(join(folder, `${one.name}.stops.json`), `${JSON.stringify(body.stopping_strings, null, 4)}\n`, 'utf8');
            writeFileSync(join(folder, `${one.name}.reply.txt`), cleaned, 'utf8');
            console.log(`${fixture}/${one.name}`);
            await page.close();
        } finally {
            server.kill();
            await new Promise((done) => server.on('exit', done));
        }
    }
}

const browser = await chromium.launch();
try {
    const wanted = process.argv.slice(3);
    for (const fixture of readdirSync(here, { withFileTypes: true }).filter((entry) => entry.isDirectory()).map((entry) => entry.name).sort()) {
        if (wanted.length === 0 || wanted.includes(fixture)) {
            await record(fixture, browser);
        }
    }
} finally {
    await browser.close();
    backend.close();
}
