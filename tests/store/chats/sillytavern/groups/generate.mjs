/**
 * Writes the group fixtures with the code SillyTavern 1.19.0 runs:
 * the object of `/api/groups/create` (src/endpoints/groups.js#L163),
 * the body `/api/groups/edit` writes as it is (src/endpoints/groups.js#L190),
 * and the loop of `convertSoloToGroupChat` (public/scripts/bookmarks.js#L331),
 * each serialized as SillyTavern serializes it.
 *
 * Run from the repository root: node tests/store/chats/sillytavern/groups/generate.mjs
 */
import fs from 'node:fs';
import path from 'node:path';

const here = path.dirname(new URL(import.meta.url).pathname);
const now = 1767603787042;

function create(body) {
    const id = String(now);
    return {
        id: id,
        name: body.name ?? 'New Group',
        members: body.members ?? [],
        avatar_url: body.avatar_url,
        allow_self_responses: !!body.allow_self_responses,
        activation_strategy: body.activation_strategy ?? 0,
        generation_mode: body.generation_mode ?? 0,
        disabled_members: body.disabled_members ?? [],
        fav: body.fav,
        chat_id: body.chat_id ?? id,
        chats: body.chats ?? [id],
        auto_mode_delay: body.auto_mode_delay ?? 5,
        generation_mode_join_prefix: body.generation_mode_join_prefix ?? '',
        generation_mode_join_suffix: body.generation_mode_join_suffix ?? '',
    };
}

const created = create({
    name: 'Tea "Party" ☕',
    members: ['Ada.png', 'Bob.png'],
    allow_self_responses: true,
    activation_strategy: 3,
    generation_mode: 1,
    disabled_members: ['Bob.png'],
    fav: true,
    chat_id: '2026-01-05@09h03m07s042ms',
    chats: ['2026-01-05@09h03m07s042ms'],
});
fs.writeFileSync(path.join(here, 'created.json'), JSON.stringify(created, null, 4));

const bare = create({});
fs.writeFileSync(path.join(here, 'bare.json'), JSON.stringify(bare, null, 4));

const edited = {
    ...created,
    name: 'Lone \ud83d half',
    hideMutedSprites: false,
    members: [],
    chats: ['2026-01-05@09h03m07s042ms', 'second'],
    date_added: 1767603787042.1235,
    create_date: '2026-01-05T09:03:07.042Z',
    date_last_chat: 0,
    chat_size: 0,
    extensions: {},
};
fs.writeFileSync(path.join(here, 'edited.json'), JSON.stringify(edited, null, 4));

function thumbnail(file) {
    return `/thumbnail?type=avatar&file=${encodeURIComponent(file)}`;
}

function convert(text, character) {
    const lines = text.split('\n').filter(line => line.trim()).map(line => JSON.parse(line));
    const [header, ...chat] = lines;
    const metadata = Object.assign({}, header.chat_metadata);
    delete metadata.main_chat;
    const chatHeader = { chat_metadata: metadata, user_name: 'unused', character_name: 'unused' };
    const groupChat = [...chat].map(m => structuredClone(m));
    for (let index = 0; index < groupChat.length; index++) {
        const message = groupChat[index];
        if (message.is_user || message.is_system || message.extra?.type === 'narrator' || message.force_avatar !== undefined) {
            continue;
        }
        if (!message.extra || typeof message.extra !== 'object') {
            message.extra = {};
        }
        message.name = character.name;
        message.original_avatar = character.avatar;
        message.force_avatar = thumbnail(character.avatar);
        message.extra.gen_id = now + index;
    }
    return [chatHeader, ...groupChat].map(m => JSON.stringify(m)).join('\n');
}

const solo = fs.readFileSync(path.join(here, 'solo.jsonl'), 'utf8');
fs.writeFileSync(path.join(here, 'converted.jsonl'), convert(solo, { name: 'Ada Lovelace', avatar: 'Ada #1.png' }));
