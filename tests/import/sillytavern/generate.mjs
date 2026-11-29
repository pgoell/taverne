/**
 * Writes what SillyTavern 1.19.0's `/api/chats/import` makes of each input
 * fixture, with the converters of src/endpoints/chats.js#L131-L335 copied
 * as they are, the clock held at `now`, the user named `Pat` and the
 * character `Ada`.
 *
 * `importCAIChat` throws in SillyTavern 1.19.0 on any file with a history,
 * since its `map` callback pushes onto the `newChats` it is still declaring;
 * the copy here maps each history as that function means to.
 *
 * Run from the repository root: node tests/import/sillytavern/generate.mjs
 */
import fs from 'node:fs';
import path from 'node:path';

const here = path.dirname(new URL(import.meta.url).pathname);
const now = 1767603787042;
const RealDate = Date;
globalThis.Date = class extends RealDate {
    constructor(...args) {
        super(...(args.length ? args : [now]));
    }
    static now() {
        return now;
    }
};

function tryParse(str) {
    try {
        return JSON.parse(str);
    } catch {
        return undefined;
    }
}

function importOobaChat(userName, characterName, jsonData) {
    const chat = [{
        chat_metadata: {},
        user_name: 'unused',
        character_name: 'unused',
    }];

    for (const arr of jsonData.data_visible) {
        if (arr[0]) {
            const userMessage = {
                name: userName,
                is_user: true,
                send_date: new Date().toISOString(),
                mes: arr[0],
                extra: {},
            };
            chat.push(userMessage);
        }
        if (arr[1]) {
            const charMessage = {
                name: characterName,
                is_user: false,
                send_date: new Date().toISOString(),
                mes: arr[1],
                extra: {},
            };
            chat.push(charMessage);
        }
    }

    return chat.map(obj => JSON.stringify(obj)).join('\n');
}

function importAgnaiChat(userName, characterName, jsonData) {
    const chat = [{
        chat_metadata: {},
        user_name: 'unused',
        character_name: 'unused',
    }];

    for (const message of jsonData.messages) {
        const isUser = !!message.userId;
        chat.push({
            name: isUser ? userName : characterName,
            is_user: isUser,
            send_date: new Date().toISOString(),
            mes: message.msg,
            extra: {},
        });
    }

    return chat.map(obj => JSON.stringify(obj)).join('\n');
}

function importCAIChat(userName, characterName, jsonData) {
    function convert(history) {
        const starter = {
            chat_metadata: {},
            user_name: 'unused',
            character_name: 'unused',
        };

        const historyData = history.msgs.map((msg) => ({
            name: msg.src.is_human ? userName : characterName,
            is_user: msg.src.is_human,
            send_date: new Date().toISOString(),
            mes: msg.text,
            extra: {},
        }));

        return [starter, ...historyData];
    }

    return (jsonData.histories.histories ?? []).map(history => convert(history).map(obj => JSON.stringify(obj)).join('\n'));
}

function importKoboldLiteChat(_userName, _characterName, data) {
    const inputToken = '{{[INPUT]}}';
    const outputToken = '{{[OUTPUT]}}';

    function processKoboldMessage(msg) {
        const isUser = msg.includes(inputToken);
        return {
            name: isUser ? userName : characterName,
            is_user: isUser,
            mes: msg.replaceAll(inputToken, '').replaceAll(outputToken, '').trim(),
            send_date: new Date().toISOString(),
            extra: {},
        };
    }

    const userName = String(data.savedsettings.chatname);
    const characterName = String(data.savedsettings.chatopponent).split('||$||')[0];
    const header = {
        chat_metadata: {},
        user_name: 'unused',
        character_name: 'unused',
    };
    const formattedMessages = data.actions.map(processKoboldMessage);
    if (data.prompt) {
        formattedMessages.unshift(processKoboldMessage(data.prompt));
    }
    const chatData = [header, ...formattedMessages];
    return chatData.map(obj => JSON.stringify(obj)).join('\n');
}

function flattenChubChat(userName, characterName, lines) {
    function flattenSwipe(swipe) {
        return swipe.message ? swipe.message : swipe;
    }

    function convert(line) {
        const lineData = tryParse(line);
        if (!lineData) return line;

        if (lineData.mes && lineData.mes.message) {
            lineData.mes = lineData?.mes.message;
        }

        if (lineData?.swipes && Array.isArray(lineData.swipes)) {
            lineData.swipes = lineData.swipes.map(swipe => flattenSwipe(swipe));
        }

        return JSON.stringify(lineData);
    }

    return (lines ?? []).map(convert).join('\n');
}

function importRisuChat(userName, characterName, jsonData) {
    const chat = [{
        chat_metadata: {},
        user_name: 'unused',
        character_name: 'unused',
    }];

    for (const message of jsonData.data.message) {
        const isUser = message.role === 'user';
        chat.push({
            name: message.name ?? (isUser ? userName : characterName),
            is_user: isUser,
            send_date: new Date(Number(message.time ?? Date.now())).toISOString(),
            mes: message.data ?? '',
            extra: {},
        });
    }

    return chat.map(obj => JSON.stringify(obj)).join('\n');
}

const userName = 'Pat';
const characterName = 'Ada';
const read = (name) => fs.readFileSync(path.join(here, name), 'utf8');
const write = (name, chat) => fs.writeFileSync(path.join(here, name), chat, 'utf8');

write('ooba.out.jsonl', importOobaChat(userName, characterName, JSON.parse(read('ooba.json'))));
write('agnai.out.jsonl', importAgnaiChat(userName, characterName, JSON.parse(read('agnai.json'))));
importCAIChat(userName, characterName, JSON.parse(read('cai.json')))
    .forEach((chat, index) => write(`cai.out${index + 1}.jsonl`, chat));
write('kobold.out.jsonl', importKoboldLiteChat(userName, characterName, JSON.parse(read('kobold.json'))));
write('risu.out.jsonl', importRisuChat(userName, characterName, JSON.parse(read('risu.json'))));
write('chub.out.jsonl', flattenChubChat(userName, characterName, read('chub.jsonl').split('\n')));
