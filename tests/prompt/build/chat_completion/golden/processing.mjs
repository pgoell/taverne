/**
 * Records what SillyTavern 1.19.0's own post-processing makes of the messages
 * below, in every mode, so the Rust goldens in `processing.json` come from
 * that release rather than from this crate.
 *
 * `PROMPT_PROCESSING_TYPE`, `postProcessPrompt` (85) and `mergeMessages`
 * (827) are copied in from `src/prompt-converters.js` with their line
 * comments dropped.
 * `getConfigValue` stands in for the `config.yaml` read and answers the
 * default it is given, and `names` stands in for `getPromptNames`, which reads
 * the same three keys off the request.
 *
 *   node tests/prompt/build/chat_completion/golden/processing.mjs
 */
import crypto from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const getConfigValue = (_key, fallback) => fallback;

const PROMPT_PLACEHOLDER = getConfigValue('promptPlaceholder', 'Let\'s get started.');

const PROMPT_PROCESSING_TYPE = {
    NONE: '',
    /** @deprecated Use MERGE instead. */
    CLAUDE: 'claude',
    MERGE: 'merge',
    MERGE_TOOLS: 'merge_tools',
    SEMI: 'semi',
    SEMI_TOOLS: 'semi_tools',
    STRICT: 'strict',
    STRICT_TOOLS: 'strict_tools',
    SINGLE: 'single',
};

/**
 * Applies a post-processing step to the generated messages.
 * @param {object[]} messages Messages to post-process
 * @param {string} type Prompt conversion type
 * @param {PromptNames} names Prompt names
 * @returns
 */
function postProcessPrompt(messages, type, names) {
    switch (type) {
        case PROMPT_PROCESSING_TYPE.MERGE:
        case PROMPT_PROCESSING_TYPE.CLAUDE:
            return mergeMessages(messages, names, { strict: false, placeholders: false, single: false, tools: false });
        case PROMPT_PROCESSING_TYPE.MERGE_TOOLS:
            return mergeMessages(messages, names, { strict: false, placeholders: false, single: false, tools: true });
        case PROMPT_PROCESSING_TYPE.SEMI:
            return mergeMessages(messages, names, { strict: true, placeholders: false, single: false, tools: false });
        case PROMPT_PROCESSING_TYPE.SEMI_TOOLS:
            return mergeMessages(messages, names, { strict: true, placeholders: false, single: false, tools: true });
        case PROMPT_PROCESSING_TYPE.STRICT:
            return mergeMessages(messages, names, { strict: true, placeholders: true, single: false, tools: false });
        case PROMPT_PROCESSING_TYPE.STRICT_TOOLS:
            return mergeMessages(messages, names, { strict: true, placeholders: true, single: false, tools: true });
        case PROMPT_PROCESSING_TYPE.SINGLE:
            return mergeMessages(messages, names, { strict: true, placeholders: false, single: true, tools: false });
        default:
            return messages;
    }
}

/**
 * Merge messages with the same consecutive role, removing names if they exist.
 * @param {any[]} messages Messages to merge
 * @param {PromptNames} names Prompt names
 * @param {object} options Options for merging
 * @param {boolean} [options.strict] Enable strict mode: only allow one system message at the start, force user first message
 * @param {boolean} [options.placeholders] Add user placeholders to the messages in strict mode
 * @param {boolean} [options.single] Force every role to be user, merging all messages into one
 * @param {boolean} [options.tools] Allow tool calls in the prompt. If false, tool call messages are removed.
 * @returns {any[]} Merged messages
 */
function mergeMessages(messages, names, { strict = false, placeholders = false, single = false, tools = false } = {}) {
    let mergedMessages = [];

    /** @type {Map<string,object>} */
    const contentTokens = new Map();

    messages.forEach((message) => {
        if (!message.content) {
            message.content = '';
        }
        if (Array.isArray(message.content)) {
            const text = message.content.map((content) => {
                if (content.type === 'text') {
                    return content.text;
                }
                if (['image_url', 'video_url', 'audio_url'].includes(content.type)) {
                    const token = crypto.randomBytes(32).toString('base64');
                    contentTokens.set(token, content);
                    return token;
                }
                return '';
            }).join('\n\n');
            message.content = text;
        }
        if (message.role === 'system' && message.name === 'example_assistant') {
            if (names.charName && !message.content.startsWith(`${names.charName}: `) && !names.startsWithGroupName(message.content)) {
                message.content = `${names.charName}: ${message.content}`;
            }
        }
        if (message.role === 'system' && message.name === 'example_user') {
            if (names.userName && !message.content.startsWith(`${names.userName}: `)) {
                message.content = `${names.userName}: ${message.content}`;
            }
        }
        if (message.name && message.role !== 'system') {
            if (!message.content.startsWith(`${message.name}: `)) {
                message.content = `${message.name}: ${message.content}`;
            }
        }
        if (message.role === 'tool' && !tools) {
            message.role = 'user';
        }
        if (single) {
            if (message.role === 'assistant') {
                if (names.charName && !message.content.startsWith(`${names.charName}: `) && !names.startsWithGroupName(message.content)) {
                    message.content = `${names.charName}: ${message.content}`;
                }
            }
            if (message.role === 'user') {
                if (names.userName && !message.content.startsWith(`${names.userName}: `)) {
                    message.content = `${names.userName}: ${message.content}`;
                }
            }

            message.role = 'user';
        }
        delete message.name;
        if (!tools) {
            delete message.tool_calls;
            delete message.tool_call_id;
        }
    });

    messages.forEach((message) => {
        if (mergedMessages.length > 0 && mergedMessages[mergedMessages.length - 1].role === message.role && message.content && message.role !== 'tool') {
            mergedMessages[mergedMessages.length - 1].content += '\n\n' + message.content;
        } else {
            mergedMessages.push(message);
        }
    });

    if (mergedMessages.length === 0) {
        mergedMessages.unshift({
            role: 'user',
            content: PROMPT_PLACEHOLDER,
        });
    }

    if (contentTokens.size > 0) {
        mergedMessages.forEach((message) => {
            const hasValidToken = Array.from(contentTokens.keys()).some(token => message.content.includes(token));

            if (hasValidToken) {
                const splitContent = message.content.split('\n\n');
                const mergedContent = [];

                splitContent.forEach((content) => {
                    if (contentTokens.has(content)) {
                        mergedContent.push(contentTokens.get(content));
                    } else {
                        if (mergedContent.length > 0 && mergedContent[mergedContent.length - 1].type === 'text') {
                            mergedContent[mergedContent.length - 1].text += `\n\n${content}`;
                        } else {
                            mergedContent.push({ type: 'text', text: content });
                        }
                    }
                });

                message.content = mergedContent;
            }
        });
    }

    if (strict) {
        for (let i = 0; i < mergedMessages.length; i++) {
            if (i > 0 && mergedMessages[i].role === 'system') {
                mergedMessages[i].role = 'user';
            }
        }
        if (mergedMessages.length && placeholders) {
            if (mergedMessages[0].role === 'system' && (mergedMessages.length === 1 || mergedMessages[1].role !== 'user')) {
                mergedMessages.splice(1, 0, { role: 'user', content: PROMPT_PLACEHOLDER });
            } else if (mergedMessages[0].role !== 'system' && mergedMessages[0].role !== 'user') {
                mergedMessages.unshift({ role: 'user', content: PROMPT_PLACEHOLDER });
            }
        }
        return mergeMessages(mergedMessages, names, { strict: false, placeholders, single: false, tools });
    }

    return mergedMessages;
}

const names = {
    charName: 'Zoe',
    userName: 'Ada',
    groupNames: ['Zoe', 'Bram'],
    startsWithGroupName: function (message) {
        return this.groupNames.some(name => message.startsWith(`${name}: `));
    },
};

const cases = [
    {
        label: 'examples and history',
        messages: [
            { role: 'system', content: 'Write Zoe\'s next reply.' },
            { role: 'system', content: 'Zoe surveys the district.' },
            { role: 'system', content: '[Example Chat]' },
            { role: 'system', content: 'Hello?', name: 'example_user' },
            { role: 'system', content: 'Still dry up here.', name: 'example_assistant' },
            { role: 'system', content: 'Bram: I brought rope.', name: 'example_assistant' },
            { role: 'system', content: '[Start a new Chat]' },
            { role: 'assistant', content: 'The water is rising.' },
            { role: 'user', content: 'How fast?' },
            { role: 'user', content: 'Answer me.' },
            { role: 'system', content: '[Ada looks worried.]' },
            { role: 'assistant', content: 'Fast.' },
        ],
    },
    {
        label: 'names in completion',
        messages: [
            { role: 'system', content: 'Main prompt.' },
            { role: 'user', content: 'Hi there.', name: 'Ada' },
            { role: 'assistant', content: 'Zoe: Already named.', name: 'Zoe' },
            { role: 'assistant', content: 'And again.', name: 'Zoe' },
        ],
    },
    {
        label: 'assistant first',
        messages: [
            { role: 'assistant', content: 'I speak first.' },
            { role: 'user', content: '' },
            { role: 'user', content: 'Then me.' },
        ],
    },
    {
        label: 'system alone',
        messages: [
            { role: 'system', content: 'Only a system prompt.' },
        ],
    },
    {
        label: 'nothing',
        messages: [],
    },
];

const modes = Object.values(PROMPT_PROCESSING_TYPE).filter(mode => mode !== PROMPT_PROCESSING_TYPE.CLAUDE);
const recorded = cases.map(({ label, messages }) => ({
    label,
    messages,
    processed: Object.fromEntries(modes.map(mode => [
        mode,
        postProcessPrompt(structuredClone(messages), mode, names),
    ])),
}));

const here = dirname(fileURLToPath(import.meta.url));
const out = {
    names: { char: names.charName, user: names.userName, group: names.groupNames },
    placeholder: PROMPT_PLACEHOLDER,
    cases: recorded,
};
writeFileSync(join(here, 'processing.json'), JSON.stringify(out, null, 4) + '\n');
