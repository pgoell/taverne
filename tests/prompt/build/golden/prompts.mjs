/**
 * The functions that shape one text, copied in from SillyTavern 1.19.0:
 * `stringFormat` of `public/scripts/utils.js`, `baseChatReplace` (3341) and
 * `getExtensionPrompt` (3296) and `parseMesExamples` (3501) of
 * `public/script.js`, and `setOpenAIMessages` (570),
 * `setOpenAIMessageExamples` (656), `parseExampleIntoIndividual` (729),
 * `formatWorldInfo` (789), `getPromptPosition` (1136) and `getPromptRole`
 * (1156) of `public/scripts/openai.js`.
 */
import { st, substituteParams, extension_prompt_types, extension_prompt_roles, system_message_types } from './globals.mjs';

/** `stringFormat` of `public/scripts/utils.js`. */
export function stringFormat(format, ...args) {
    return format.replace(/{(\d+)}/g, function (match, number) {
        return typeof args[number] != 'undefined' ? args[number] : match;
    });
}

/** `baseChatReplace` of `public/script.js`, without `collapseNewlines`. */
export function baseChatReplace(value) {
    if (typeof value === 'string' && value.length > 0) {
        value = substituteParams(value);
        if (st.power_user.collapse_newlines) {
            value = value.replace(/\n+/g, '\n');
        }
        value = value.replace(/\r/g, '');
    }
    return value;
}

/** `getExtensionPrompt` of `public/script.js`, without its filter callbacks. */
export function getExtensionPrompt(position = extension_prompt_types.IN_PROMPT, depth = undefined, separator = '\n', role = undefined, wrap = true) {
    const prompts = Object.keys(st.extension_prompts)
        .sort()
        .map((x) => st.extension_prompts[x])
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

/** `setOpenAIMessages` of `openai.js`, without media, tools and reasoning. */
export function setOpenAIMessages(chat) {
    let j = 0;
    const messages = [];
    for (let i = chat.length - 1; i >= 0; i--) {
        let role = chat[j].is_user ? 'user' : 'assistant';
        let content = chat[j].mes;
        if (chat[j].extra?.type === system_message_types.NARRATOR) {
            role = 'system';
        }
        content = content.replace(/\r/gm, '');
        messages[i] = { 'role': role, 'content': content, name: chat[j].name };
        j++;
    }
    return messages;
}

export function setOpenAIMessageExamples(mesExamplesArray) {
    const examples = [];
    for (let item of mesExamplesArray) {
        let replaced = item.replace(/<START>/i, '{Example Dialogue:}').replace(/\r/gm, '');
        let parsed = parseExampleIntoIndividual(replaced, true);
        examples.push(parsed);
    }
    return examples;
}

/** `parseMesExamples` of `public/script.js`, for `main_api === 'openai'`. */
export function parseMesExamples(examplesStr) {
    if (!examplesStr || examplesStr.length === 0 || examplesStr === '<START>') {
        return [];
    }
    if (!examplesStr.startsWith('<START>')) {
        examplesStr = '<START>\n' + examplesStr.trim();
    }
    const blockHeading = '<START>\n';
    return examplesStr.split(/<START>/gi).slice(1).map(block => `${blockHeading}${block.trim()}\n`);
}

/** `parseExampleIntoIndividual` of `openai.js`, without the group names. */
export function parseExampleIntoIndividual(messageExampleString, appendNamesForGroup = true) {
    let result = [];
    let tmp = messageExampleString.split('\n');
    let cur_msg_lines = [];
    let in_user = false;
    let in_bot = false;
    let botName = st.name2;

    function add_msg(name, role, system_name) {
        let parsed_msg = cur_msg_lines.join('\n').replace(name + ':', '').trim();
        result.push({ 'role': role, 'content': parsed_msg, 'name': system_name });
        cur_msg_lines = [];
    }
    for (let i = 1; i < tmp.length; i++) {
        let cur_str = tmp[i];
        if (cur_str.startsWith(st.name1 + ':')) {
            in_user = true;
            if (in_bot) {
                add_msg(botName, 'system', 'example_assistant');
            }
            in_bot = false;
        } else if (cur_str.startsWith(st.name2 + ':')) {
            in_bot = true;
            if (in_user) {
                add_msg(st.name1, 'system', 'example_user');
            }
            in_user = false;
        }
        cur_msg_lines.push(cur_str);
    }
    if (in_user) {
        add_msg(st.name1, 'system', 'example_user');
    } else if (in_bot) {
        add_msg(botName, 'system', 'example_assistant');
    }
    return result;
}

export function formatWorldInfo(value) {
    if (!value) {
        return '';
    }
    const format = st.oai_settings.wi_format;
    if (!format.trim()) {
        return value;
    }
    return stringFormat(format, value);
}

export function getPromptPosition(position) {
    if (position == extension_prompt_types.BEFORE_PROMPT) {
        return 'start';
    }
    if (position == extension_prompt_types.IN_PROMPT) {
        return 'end';
    }
    return false;
}

export function getPromptRole(role) {
    switch (role) {
        case extension_prompt_roles.SYSTEM:
            return 'system';
        case extension_prompt_roles.USER:
            return 'user';
        case extension_prompt_roles.ASSISTANT:
            return 'assistant';
        default:
            return 'system';
    }
}
