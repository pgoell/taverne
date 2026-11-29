/**
 * Records the expected injections with SillyTavern's own code, so the Rust
 * goldens come from that release rather than from this crate.
 *
 * The functions below are SillyTavern 1.19.0's, copied in with their imports
 * stubbed: `getExtensionPrompt` and `doChatInject` of `public/script.js`,
 * `populationInjectionPrompts` of `public/scripts/openai.js`, and
 * `formatInstructModeChat` of `public/scripts/instruct-mode.js`. What they
 * answer for `cases.json` is written beside it.
 *
 * `substituteParams` is a stub for the two macros `cases.json` uses, because
 * the real one pulls in the whole browser. Everything else is verbatim, so a
 * golden that moves says one of those four functions was read wrong.
 *
 *   node tests/prompt/injection/golden/record.mjs
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const cases = JSON.parse(readFileSync(join(here, 'cases.json'), 'utf8'));

const extension_prompt_types = { NONE: -1, IN_PROMPT: 0, IN_CHAT: 1, BEFORE_PROMPT: 2 };
const extension_prompt_roles = { SYSTEM: 0, USER: 1, ASSISTANT: 2 };
const names_behavior_types = { NONE: 'none', FORCE: 'force', ALWAYS: 'always' };
const force_output_sequence = { FIRST: 1, LAST: 2 };
const system_message_types = { NARRATOR: 'narrator' };
const MAX_INJECTION_DEPTH = 10000;

const name1 = cases.name1;
const name2 = cases.name2;
const instruct = cases.instruct;
let extension_prompts = {};

/** Stands in for `substituteParams`, which the real one does with the browser. */
function substituteParams(text) {
    return String(text).replace(/{{user}}/gi, name1).replace(/{{char}}/gi, name2);
}

/** `getExtensionPrompt` of `public/script.js`, without its filter callbacks. */
function getExtensionPrompt(position = extension_prompt_types.IN_PROMPT, depth = undefined, separator = '\n', role = undefined, wrap = true) {
    const prompts = Object.keys(extension_prompts)
        .sort()
        .map((x) => extension_prompts[x])
        .filter(x => x.position == position && x.value)
        .filter(x => depth === undefined || x.depth === undefined || x.depth === depth)
        .filter(x => role === undefined || x.role === undefined || x.role === role);

    let values = prompts.map(x => x.value.trim()).join(separator);
    if (wrap && values.length && !values.startsWith(separator)) {
        values = separator + values;
    }
    if (wrap && values.length && !values.endsWith(separator)) {
        values = values + separator;
    }
    if (values.length) {
        values = substituteParams(values);
    }
    return values;
}

/** `doChatInject` of `public/script.js`. */
function doChatInject(messages, isContinue) {
    let totalInsertedMessages = 0;
    messages.reverse();

    for (let i = 0; i <= MAX_INJECTION_DEPTH; i++) {
        const roles = [extension_prompt_roles.SYSTEM, extension_prompt_roles.USER, extension_prompt_roles.ASSISTANT];
        const names = {
            [extension_prompt_roles.SYSTEM]: '',
            [extension_prompt_roles.USER]: name1,
            [extension_prompt_roles.ASSISTANT]: name2,
        };
        const roleMessages = [];
        const separator = '\n';
        const wrap = false;

        for (const role of roles) {
            const extensionPrompt = String(getExtensionPrompt(extension_prompt_types.IN_CHAT, i, separator, role, wrap)).trimStart();
            const isNarrator = role === extension_prompt_roles.SYSTEM;
            const isUser = role === extension_prompt_roles.USER;
            const name = names[role];

            if (extensionPrompt) {
                roleMessages.push({
                    name: name,
                    is_user: isUser,
                    mes: extensionPrompt,
                    extra: {
                        type: isNarrator ? system_message_types.NARRATOR : null,
                    },
                });
            }
        }

        if (roleMessages.length) {
            const depth = isContinue && i === 0 ? 1 : i;
            const injectIdx = Math.min(depth + totalInsertedMessages, messages.length);
            messages.splice(injectIdx, 0, ...roleMessages);
            totalInsertedMessages += roleMessages.length;
        }
    }

    messages.reverse();
    return messages;
}

/** The extension prompt half of `populationInjectionPrompts` of `openai.js`. */
function populationInjectionPrompts(messages) {
    let totalInsertedMessages = 0;

    const roleTypes = {
        'system': extension_prompt_roles.SYSTEM,
        'user': extension_prompt_roles.USER,
        'assistant': extension_prompt_roles.ASSISTANT,
    };

    for (let i = 0; i <= MAX_INJECTION_DEPTH; i++) {
        const roleMessages = [];
        const separator = '\n';
        const wrap = false;

        const roles = ['system', 'user', 'assistant'];
        for (const role of roles) {
            const extensionPrompt = getExtensionPrompt(extension_prompt_types.IN_CHAT, i, separator, roleTypes[role], wrap);
            const jointPrompt = [extensionPrompt].filter(x => x).map(x => x.trim()).join(separator);

            if (jointPrompt && jointPrompt.length) {
                roleMessages.push({ 'role': role, 'content': jointPrompt, injected: true });
            }
        }

        if (roleMessages.length) {
            const injectIdx = i + totalInsertedMessages;
            messages.splice(injectIdx, 0, ...roleMessages);
            totalInsertedMessages += roleMessages.length;
        }
    }

    return messages.reverse();
}

/** `formatInstructModeChat` of `public/scripts/instruct-mode.js`. */
function formatInstructModeChat(name, mes, isUser, isNarrator, forceAvatar, name1, name2, forceOutputSequence) {
    let includeNames = isNarrator ? false : instruct.names_behavior === names_behavior_types.ALWAYS;

    if (!isNarrator && instruct.names_behavior === names_behavior_types.FORCE && (forceAvatar && name !== name1)) {
        includeNames = true;
    }

    function getPrefix() {
        if (isNarrator) {
            return instruct.system_same_as_user ? instruct.input_sequence : instruct.system_sequence;
        }

        if (isUser) {
            if (forceOutputSequence === force_output_sequence.FIRST) {
                return instruct.first_input_sequence || instruct.input_sequence;
            }

            if (forceOutputSequence === force_output_sequence.LAST) {
                return instruct.last_input_sequence || instruct.input_sequence;
            }

            return instruct.input_sequence;
        }

        if (forceOutputSequence === force_output_sequence.FIRST) {
            return instruct.first_output_sequence || instruct.output_sequence;
        }

        if (forceOutputSequence === force_output_sequence.LAST) {
            return instruct.last_output_sequence || instruct.output_sequence;
        }

        return instruct.output_sequence;
    }

    function getSuffix() {
        if (isNarrator) {
            return instruct.system_same_as_user ? instruct.input_suffix : instruct.system_suffix;
        }

        if (isUser) {
            return instruct.input_suffix;
        }

        return instruct.output_suffix;
    }

    let prefix = getPrefix() || '';
    let suffix = getSuffix() || '';

    if (instruct.macro) {
        prefix = substituteParams(prefix);
        prefix = prefix.replace(/{{name}}/gi, name || 'System');

        suffix = substituteParams(suffix);
        suffix = suffix.replace(/{{name}}/gi, name || 'System');
    }

    if (!suffix && instruct.wrap) {
        suffix = '\n';
    }

    const separator = instruct.wrap ? '\n' : '';

    const textArray = includeNames && name ? [prefix, `${name}: ${mes}` + suffix] : [prefix, mes + suffix];
    const text = textArray.filter(x => x).join(separator);

    return text;
}

/** `formatMessageHistoryItem` of `public/script.js`, instruct mode only. */
function formatMessageHistoryItem(chatItem) {
    const isNarratorType = chatItem?.extra?.type === system_message_types.NARRATOR;
    const characterName = chatItem?.name ? chatItem.name : name2;
    const itemName = chatItem.is_user ? chatItem.name : characterName;
    return formatInstructModeChat(itemName, chatItem.mes, chatItem.is_user, isNarratorType, chatItem.force_avatar, name1, name2, false);
}

/** `setOpenAIMessages` of `openai.js`, reduced to the role and the text. */
function setOpenAIMessages(chat) {
    return chat
        .map((message) => ({
            role: message.extra?.type === system_message_types.NARRATOR ? 'system' : (message.is_user ? 'user' : 'assistant'),
            content: message.mes.replace(/\r/gm, ''),
        }))
        .reverse();
}

const chat = () => structuredClone(cases.chat);

extension_prompts = structuredClone(cases.prompts);
const forText = doChatInject(chat(), false);
writeFileSync(join(here, 'text-completion.txt'), forText.map(formatMessageHistoryItem).join(''), 'utf8');

extension_prompts = structuredClone(cases.prompts);
const forChat = populationInjectionPrompts(setOpenAIMessages(chat()));
writeFileSync(join(here, 'chat-completion.json'), `${JSON.stringify(forChat, null, 4)}\n`, 'utf8');

const anchors = cases.anchors.map((one) => {
    extension_prompts = structuredClone(one.prompts);
    return {
        label: one.label,
        before: getExtensionPrompt(extension_prompt_types.BEFORE_PROMPT).trim(),
        after: getExtensionPrompt(extension_prompt_types.IN_PROMPT).trim(),
    };
});
writeFileSync(join(here, 'anchors.json'), `${JSON.stringify(anchors, null, 4)}\n`, 'utf8');

console.log('text-completion.txt, chat-completion.json, anchors.json');
