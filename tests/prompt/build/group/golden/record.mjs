/**
 * Records the expected group chat prompts by running SillyTavern itself: its
 * server, its page in a headless Chromium and its own `Generate`, against a
 * fake backend that writes down the request it is sent. A forced speaker
 * (`force_chid`) stands in for the group's activation strategy, so every case
 * is deterministic.
 *
 * `cast/` holds the three member cards and the group chat every fixture shares,
 * and `patch.json` here the settings they share. Each other folder is one
 * fixture: its `patch.json` holds the group object and the cases. A case names
 * the member it forces as the speaker, the reply the fake backend returns and
 * the settings it patches. For each the recorder merges, in this order, the
 * settings SillyTavern ships
 * (`default/content/settings.json`), the presets the root `patch.json` names
 * from `default/content/presets`, the root `patch.json`'s own `settings`, the
 * fixture's `settings` and the case's `settings`.
 *
 * Per fixture the recorder writes `settings.json`, the merge up to but not
 * including any case's `settings`, which the Rust test reads and patches with
 * that case's own `settings` from `patch.json`. Per case it writes, by the
 * `main_api` the case ends up with:
 *
 * - `textgenerationwebui`: `<case>.prompt.txt`, the `prompt` SillyTavern sent,
 *   `<case>.stops.json`, the `stopping_strings` it sent, and `<case>.reply.txt`,
 *   what `cleanUpMessage` and `cleanGroupMessage` made of the fake reply;
 * - `openai`: `<case>.messages.json`, the `messages` array that reached the
 *   fake OpenAI-compatible backend. SillyTavern's server forwards a custom
 *   source's messages unchanged (src/endpoints/backends/chat-completions.js),
 *   so these are the messages its page built.
 *
 * Playwright is resolved from the working directory, so re-recording installs
 * nothing into the repository:
 *
 *   git clone --depth 1 --branch 1.19.0 https://github.com/SillyTavern/SillyTavern st
 *   (cd st && npm ci)
 *   node <repo>/tests/prompt/build/group/golden/record.mjs st [fixture...]
 *
 * DEBUG=1 forwards the page's console to stderr.
 */
import { spawn } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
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

const ST_PORT = 8124;
const BACKEND_PORT = 5123;
const CAST = ['Bob', 'Cleo', 'Dan'];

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

function json(...parts) {
    return JSON.parse(readFileSync(join(...parts), 'utf8'));
}

const shared = json(here, 'patch.json');

function settingsFor(...patches) {
    const settings = json(st, 'default/content/settings.json');
    const presets = shared.presets;
    merge(settings.power_user.instruct, { ...json(st, 'default/content/presets/instruct', `${presets.instruct}.json`), enabled: true, preset: presets.instruct });
    merge(settings.power_user.context, { ...json(st, 'default/content/presets/context', `${presets.context}.json`), preset: presets.context });
    merge(settings.oai_settings, json(st, 'default/content/presets/openai', `${presets.openai}.json`));
    for (const patch of [shared.settings, ...patches]) {
        merge(settings, patch ?? {});
    }
    return settings;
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
            response.end(JSON.stringify({ choices: [{ text: reply, index: 0, finish_reason: 'stop' }] }));
            pending?.(JSON.parse(body));
        } else if (request.url.endsWith('/v1/chat/completions')) {
            response.end(JSON.stringify({ choices: [{ message: { role: 'assistant', content: reply }, index: 0, finish_reason: 'stop' }] }));
            pending?.(JSON.parse(body));
        } else {
            response.statusCode = 404;
            response.end('{}');
        }
    });
});
await new Promise((done) => backend.listen(BACKEND_PORT, '127.0.0.1', done));

async function startServer(dataRoot) {
    const server = spawn('node', ['server.js', '--port', String(ST_PORT), '--dataRoot', dataRoot, '--browserLaunchEnabled', 'false'], { cwd: st, stdio: ['ignore', 'pipe', 'pipe'] });
    if (process.env.DEBUG) server.stderr.on('data', (chunk) => process.stderr.write(`  server: ${chunk}`));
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

function prepare(group, settings) {
    const root = mkdtempSync(join(tmpdir(), 'taverne-group-golden-'));
    const user = join(root, 'default-user');
    for (const sub of ['characters', 'chats', 'worlds', 'User Avatars', 'groups', 'group chats']) {
        mkdirSync(join(user, sub), { recursive: true });
    }
    writeFileSync(join(user, 'settings.json'), JSON.stringify(settings, null, 4), 'utf8');
    const picture = readFileSync(join(st, 'public/img/ai4.png'));
    for (const name of CAST) {
        const card = json(here, 'cast', `${name}.json`);
        writeFileSync(join(user, 'characters', `${name}.png`), write(picture, JSON.stringify(card)));
    }
    copyFileSync(join(st, 'public/img/ai4.png'), join(user, 'User Avatars', settings.user_avatar));
    writeFileSync(join(user, 'groups', `${group.id}.json`), JSON.stringify(group, null, 4), 'utf8');
    copyFileSync(join(here, 'cast', 'chat.jsonl'), join(user, 'group chats', `${group.chat_id}.jsonl`));
    return root;
}

async function open(browser, group, speaker) {
    const page = await browser.newPage();
    page.on('pageerror', (error) => console.error(`  page: ${error.message}`));
    if (process.env.DEBUG) page.on('console', (message) => console.error(`  console: ${message.text()}`));
    await page.goto(`http://127.0.0.1:${ST_PORT}/`);
    await page.waitForFunction(() => window.SillyTavern?.getContext?.().characters?.length > 0, null, { timeout: 60000 });
    await page.waitForFunction(async (id) => {
        const context = window.SillyTavern.getContext();
        if (context.groupId === id) return context.chat.length > 0;
        const { openGroupById } = await import('/scripts/group-chats.js');
        await openGroupById(id);
        return false;
    }, group.id, { timeout: 60000, polling: 2000 });
    await page.waitForTimeout(1000);
    const chid = await page.evaluate((avatar) => window.SillyTavern.getContext().characters.findIndex((one) => one.avatar === avatar), `${speaker}.png`);
    if (chid < 0) throw new Error(`No member ${speaker} in group ${group.id}`);
    return { page, chid };
}

async function connect(page, api) {
    const button = api === 'openai' ? '#api_button_openai' : '#api_button_textgenerationwebui';
    await page.evaluate((one) => window.jQuery(one).trigger('click'), button);
    await page.waitForFunction(() => window.SillyTavern.getContext().onlineStatus !== 'no_connection', null, { timeout: 30000 });
}

async function record(fixture, browser) {
    const folder = join(here, fixture);
    const patch = json(folder, 'patch.json');
    writeFileSync(join(folder, 'settings.json'), `${JSON.stringify(settingsFor(patch.settings), null, 4)}\n`, 'utf8');
    for (const one of patch.cases) {
        const settings = settingsFor(patch.settings, one.settings);
        const server = await startServer(prepare(patch.group, settings));
        try {
            const { page, chid } = await open(browser, patch.group, one.speaker);
            await connect(page, settings.main_api);

            reply = one.reply ?? '';
            const sent = new Promise((done) => { pending = done; });
            await page.evaluate((id) => { window.SillyTavern.getContext().generate('normal', { force_chid: id }); }, chid);
            const body = await sent;
            await page.waitForFunction(() => !window.SillyTavern.getContext().streamingProcessor && document.querySelector('#send_but')?.offsetParent !== null, null, { timeout: 30000 }).catch(() => {});
            await page.waitForTimeout(1500);

            if (settings.main_api === 'openai') {
                writeFileSync(join(folder, `${one.name}.messages.json`), `${JSON.stringify(body.messages, null, 4)}\n`, 'utf8');
            } else {
                const cleaned = await page.evaluate(() => {
                    const context = window.SillyTavern.getContext();
                    return context.chat[context.chat.length - 1].mes;
                });
                writeFileSync(join(folder, `${one.name}.prompt.txt`), body.prompt, 'utf8');
                writeFileSync(join(folder, `${one.name}.stops.json`), `${JSON.stringify(body.stopping_strings, null, 4)}\n`, 'utf8');
                writeFileSync(join(folder, `${one.name}.reply.txt`), cleaned, 'utf8');
            }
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
    const fixtures = readdirSync(here, { withFileTypes: true })
        .filter((entry) => entry.isDirectory() && entry.name !== 'cast')
        .map((entry) => entry.name)
        .sort();
    for (const fixture of fixtures) {
        if (wanted.length === 0 || wanted.includes(fixture)) {
            await record(fixture, browser);
        }
    }
} finally {
    await browser.close();
    backend.close();
}
