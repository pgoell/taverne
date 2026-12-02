/**
 * Records the expected chat completion messages with SillyTavern's own code,
 * so the Rust goldens come from that release rather than from this crate.
 *
 * The functions below are SillyTavern 1.19.0's, copied in from
 * `public/scripts/openai.js` with their imports stubbed:
 * `populationInjectionPrompts` (810), `populateChatHistory` (885),
 * `populateDialogueExamples` (1101), `populateChatCompletion` (1185),
 * `preparePromptsForChatCompletion` (1367) and `prepareOpenAIMessages`
 * (1542). The classes it builds the prompt with are in `classes.mjs`, the
 * functions that shape one text in `prompts.mjs`, and the globals and the two
 * stubs in `globals.mjs`, which says what those two stand in for.
 *
 * `record` at the end stands in for the `Generate` steps that read the card,
 * the persona and the world info before any of this runs.
 *
 * Out of scope here: group chats, tool calls, media, continuing a message
 * and the bias.
 *
 *   node tests/prompt/build/chat_completion/golden/record.mjs
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
    ChatCompletion,
    Message,
    MessageCollection,
    Prompt,
    PromptManager,
    TokenBudgetExceededError,
} from './classes.mjs';
import {
    INJECTION_POSITION,
    MAX_INJECTION_DEPTH,
    ORDER_CHARACTER,
    extension_prompt_roles,
    extension_prompt_types,
    persona_description_positions,
    st,
    substituteParams,
} from './globals.mjs';
import {
    baseChatReplace,
    formatWorldInfo,
    getExtensionPrompt,
    getPromptPosition,
    getPromptRole,
    parseMesExamples,
    setOpenAIMessageExamples,
    setOpenAIMessages,
} from './prompts.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const cases = JSON.parse(readFileSync(join(here, 'cases.json'), 'utf8'));

function populationInjectionPrompts(prompts, messages) {
    let totalInsertedMessages = 0;

    const roleTypes = {
        'system': extension_prompt_roles.SYSTEM,
        'user': extension_prompt_roles.USER,
        'assistant': extension_prompt_roles.ASSISTANT,
    };

    for (let i = 0; i <= MAX_INJECTION_DEPTH; i++) {
        const depthPrompts = prompts.filter(prompt => prompt.injection_depth === i && prompt.content);

        const roleMessages = [];
        const separator = '\n';
        const wrap = false;

        const extensionPromptsOrder = '100';
        const orderGroups = {
            [extensionPromptsOrder]: [],
        };
        for (const prompt of depthPrompts) {
            const order = prompt.injection_order ?? 100;
            if (!orderGroups[order]) {
                orderGroups[order] = [];
            }
            orderGroups[order].push(prompt);
        }

        const orders = Object.keys(orderGroups).sort((a, b) => +b - +a);
        for (const order of orders) {
            const orderPrompts = orderGroups[order];

            const roles = ['system', 'user', 'assistant'];
            for (const role of roles) {
                const rolePrompts = orderPrompts
                    .filter(prompt => prompt.role === role)
                    .map(x => x.content)
                    .join(separator);

                const extensionPrompt = order === extensionPromptsOrder
                    ? getExtensionPrompt(extension_prompt_types.IN_CHAT, i, separator, roleTypes[role], wrap)
                    : '';
                const jointPrompt = [rolePrompts, extensionPrompt].filter(x => x).map(x => x.trim()).join(separator);

                if (jointPrompt && jointPrompt.length) {
                    roleMessages.push({ 'role': role, 'content': jointPrompt, injected: true });
                }
            }
        }

        if (roleMessages.length) {
            const injectIdx = i + totalInsertedMessages;
            messages.splice(injectIdx, 0, ...roleMessages);
            totalInsertedMessages += roleMessages.length;
        }
    }

    messages = messages.reverse();
    return messages;
}

function populateChatHistory(messages, prompts, chatCompletion) {
    if (!prompts.has('chatHistory')) {
        return;
    }

    chatCompletion.add(new MessageCollection('chatHistory'), prompts.index('chatHistory'));

    const newChat = st.oai_settings.new_chat_prompt;
    const newChatMessage = Message.createAsync('system', substituteParams(newChat), 'newMainChat');
    chatCompletion.reserveBudget(newChatMessage);

    const lastChatPrompt = messages[messages.length - 1];
    const message = Message.createAsync('user', st.oai_settings.send_if_empty, 'emptyUserMessageReplacement');
    if (lastChatPrompt && lastChatPrompt.role === 'assistant' && st.oai_settings.send_if_empty && chatCompletion.canAfford(message)) {
        chatCompletion.insert(message, 'chatHistory');
    }

    const chatPool = [...messages].reverse();
    for (let index = 0; index < chatPool.length; index++) {
        const chatPrompt = chatPool[index];

        const prompt = new Prompt(chatPrompt);
        prompt.identifier = `chatHistory-${messages.length - index}`;
        const chatMessage = Message.fromPromptAsync(st.promptManager.preparePrompt(prompt));

        if (chatCompletion.canAfford(chatMessage)) {
            chatCompletion.insertAtStart(chatMessage, 'chatHistory');
        } else {
            break;
        }
    }

    chatCompletion.freeBudget(newChatMessage);
    chatCompletion.insertAtStart(newChatMessage, 'chatHistory');
}

function populateDialogueExamples(prompts, chatCompletion, messageExamples) {
    if (!prompts.has('dialogueExamples')) {
        return;
    }

    chatCompletion.add(new MessageCollection('dialogueExamples'), prompts.index('dialogueExamples'));
    if (Array.isArray(messageExamples) && messageExamples.length) {
        const newExampleChat = Message.createAsync('system', substituteParams(st.oai_settings.new_example_chat_prompt), 'newChat');
        for (const dialogue of [...messageExamples]) {
            const dialogueIndex = messageExamples.indexOf(dialogue);
            const chatMessages = [];

            for (let promptIndex = 0; promptIndex < dialogue.length; promptIndex++) {
                const prompt = dialogue[promptIndex];
                const role = 'system';
                const content = prompt.content || '';
                const identifier = `dialogueExamples ${dialogueIndex}-${promptIndex}`;

                const chatMessage = Message.createAsync(role, content, identifier);
                chatMessage.setName(prompt.name);
                chatMessages.push(chatMessage);
            }

            if (!chatCompletion.canAffordAll([newExampleChat, ...chatMessages])) {
                break;
            }

            chatCompletion.insert(newExampleChat, 'dialogueExamples');
            for (const chatMessage of chatMessages) {
                chatCompletion.insert(chatMessage, 'dialogueExamples');
            }
        }
    }
}

function populateChatCompletion(prompts, chatCompletion, { type, messages, messageExamples }) {
    const addToChatCompletion = (source, target = null) => {
        if (false === prompts.has(source)) return;

        if (st.promptManager.isPromptDisabledForActiveCharacter(source) && source !== 'main') {
            return;
        }

        const prompt = prompts.get(source);

        if (prompt.injection_position === INJECTION_POSITION.ABSOLUTE) {
            return;
        }

        const index = target ? prompts.index(target) : prompts.index(source);
        const collection = new MessageCollection(source);
        const message = Message.fromPromptAsync(prompt);
        collection.add(message);
        chatCompletion.add(collection, index);
    };

    chatCompletion.reserveBudget(3);
    addToChatCompletion('worldInfoBefore');
    addToChatCompletion('main');
    addToChatCompletion('worldInfoAfter');
    addToChatCompletion('charDescription');
    addToChatCompletion('charPersonality');
    addToChatCompletion('scenario');
    addToChatCompletion('personaDescription');

    chatCompletion.setOverriddenPrompts(prompts.overriddenPrompts);
    const controlPrompts = new MessageCollection('controlPrompts');

    const impersonateMessage = Message.fromPromptAsync(prompts.get('impersonate')) ?? null;
    if (type === 'impersonate') controlPrompts.add(impersonateMessage);

    const quietPromptMessage = Message.fromPromptAsync(prompts.get('quietPrompt')) ?? null;
    if (quietPromptMessage && quietPromptMessage.content) {
        controlPrompts.add(quietPromptMessage);
    }

    chatCompletion.reserveBudget(controlPrompts);

    const systemPrompts = ['nsfw', 'jailbreak'];
    const userRelativePrompts = prompts.collection
        .filter((prompt) => false === prompt.system_prompt && prompt.injection_position !== INJECTION_POSITION.ABSOLUTE)
        .reduce((acc, prompt) => {
            acc.push(prompt.identifier);
            return acc;
        }, []);
    const absolutePrompts = prompts.collection
        .filter((prompt) => prompt.injection_position === INJECTION_POSITION.ABSOLUTE)
        .reduce((acc, prompt) => {
            acc.push(prompt);
            return acc;
        }, []);

    for (const identifier of [...systemPrompts, ...userRelativePrompts]) {
        addToChatCompletion(identifier);
    }

    if (prompts.has('enhanceDefinitions')) addToChatCompletion('enhanceDefinitions');

    const injectToMain = (prompt, position) => {
        if (chatCompletion.has('main')) {
            const message = Message.fromPromptAsync(prompt);
            chatCompletion.insert(message, 'main', position);
        } else {
            const indexOfMain = absolutePrompts.findIndex(p => p.identifier === 'main');
            if (indexOfMain >= 0) {
                const main = absolutePrompts[indexOfMain];
                const promptCopy = new Prompt(prompt);
                promptCopy.role = main.role;
                promptCopy.injection_position = main.injection_position;
                promptCopy.injection_depth = main.injection_depth;
                promptCopy.injection_order = main.injection_order;
                const newIndex = position === 'end' ? indexOfMain + 1 : indexOfMain;
                absolutePrompts.splice(newIndex, 0, promptCopy);
            }
        }
    };

    for (const key of ['summary', 'authorsNote']) {
        if (prompts.has(key)) {
            const prompt = prompts.get(key);
            if (prompt.position) {
                injectToMain(prompt, prompt.position);
            }
        }
    }

    messages = populationInjectionPrompts(absolutePrompts, messages);

    if (st.power_user.pin_examples) {
        populateDialogueExamples(prompts, chatCompletion, messageExamples);
        populateChatHistory(messages, prompts, chatCompletion);
    } else {
        populateChatHistory(messages, prompts, chatCompletion);
        populateDialogueExamples(prompts, chatCompletion, messageExamples);
    }

    chatCompletion.freeBudget(controlPrompts);
    if (controlPrompts.collection.length) chatCompletion.add(controlPrompts);
}

function preparePromptsForChatCompletion({ scenario, charPersonality, worldInfoBefore, worldInfoAfter, charDescription, quietPrompt, systemPromptOverride, jailbreakPromptOverride, type }) {
    const scenarioText = scenario && st.oai_settings.scenario_format ? substituteParams(st.oai_settings.scenario_format) : (scenario || '');
    const charPersonalityText = charPersonality && st.oai_settings.personality_format ? substituteParams(st.oai_settings.personality_format) : (charPersonality || '');
    const impersonationPrompt = st.oai_settings.impersonation_prompt ? substituteParams(st.oai_settings.impersonation_prompt) : '';

    const systemPrompts = [
        { role: 'system', content: formatWorldInfo(worldInfoBefore), identifier: 'worldInfoBefore' },
        { role: 'system', content: formatWorldInfo(worldInfoAfter), identifier: 'worldInfoAfter' },
        { role: 'system', content: charDescription, identifier: 'charDescription' },
        { role: 'system', content: charPersonalityText, identifier: 'charPersonality' },
        { role: 'system', content: scenarioText, identifier: 'scenario' },
        { role: 'system', content: impersonationPrompt, identifier: 'impersonate' },
        { role: 'system', content: quietPrompt, identifier: 'quietPrompt' },
    ];

    const summary = st.extension_prompts['1_memory'];
    if (summary && summary.value) systemPrompts.push({
        role: getPromptRole(summary.role),
        content: summary.value,
        identifier: 'summary',
        position: getPromptPosition(summary.position),
    });

    const authorsNote = st.extension_prompts['2_floating_prompt'];
    if (authorsNote && authorsNote.value) systemPrompts.push({
        role: getPromptRole(authorsNote.role),
        content: authorsNote.value,
        identifier: 'authorsNote',
        position: getPromptPosition(authorsNote.position),
    });

    if (st.power_user.persona_description && st.power_user.persona_description_position === persona_description_positions.IN_PROMPT) {
        systemPrompts.push({ role: 'system', content: st.power_user.persona_description, identifier: 'personaDescription' });
    }

    const prompts = st.promptManager.getPromptCollection(type);

    systemPrompts.forEach(prompt => {
        const collectionPrompt = prompts.get(prompt.identifier);

        if (collectionPrompt) {
            prompt.injection_position = collectionPrompt.injection_position ?? prompt.injection_position;
            prompt.injection_depth = collectionPrompt.injection_depth ?? prompt.injection_depth;
            prompt.injection_order = collectionPrompt.injection_order ?? prompt.injection_order;
            prompt.role = collectionPrompt.role ?? prompt.role;
        }

        const newPrompt = st.promptManager.preparePrompt(prompt);
        const markerIndex = prompts.index(prompt.identifier);

        if (-1 !== markerIndex) prompts.collection[markerIndex] = newPrompt;
        else prompts.add(newPrompt);
    });

    const systemPrompt = prompts.get('main') ?? null;
    const isSystemPromptDisabled = st.promptManager.isPromptDisabledForActiveCharacter('main');
    if (systemPromptOverride && systemPrompt && systemPrompt.forbid_overrides !== true && !isSystemPromptDisabled) {
        const mainOriginalContent = systemPrompt.content;
        systemPrompt.content = systemPromptOverride;
        const mainReplacement = st.promptManager.preparePrompt(systemPrompt, mainOriginalContent);
        prompts.override(mainReplacement, prompts.index('main'));
    }

    const jailbreakPrompt = prompts.get('jailbreak') ?? null;
    const isJailbreakPromptDisabled = st.promptManager.isPromptDisabledForActiveCharacter('jailbreak');
    if (jailbreakPromptOverride && jailbreakPrompt && jailbreakPrompt.forbid_overrides !== true && !isJailbreakPromptDisabled) {
        const jbOriginalContent = jailbreakPrompt.content;
        jailbreakPrompt.content = jailbreakPromptOverride;
        const jbReplacement = st.promptManager.preparePrompt(jailbreakPrompt, jbOriginalContent);
        prompts.override(jbReplacement, prompts.index('jailbreak'));
    }

    return prompts;
}

/** `prepareOpenAIMessages` of `openai.js`, without the events and the log. */
function prepareOpenAIMessages(content) {
    const chatCompletion = new ChatCompletion();
    chatCompletion.setTokenBudget(st.oai_settings.openai_max_context, st.oai_settings.openai_max_tokens);
    let exceeded = null;

    try {
        const prompts = preparePromptsForChatCompletion(content);
        populateChatCompletion(prompts, chatCompletion, content);
    } catch (error) {
        if (error instanceof TokenBudgetExceededError) {
            exceeded = error.identifier;
        } else {
            throw error;
        }
    }

    return { chat: chatCompletion.getChat(), exceeded };
}

/** The `Generate` steps that read the card and the world info, reduced. */
function record(one) {
    st.name1 = cases.name1;
    st.name2 = cases.name2;
    st.oai_settings = { ...cases.settings, ...(one.settings ?? {}) };
    st.power_user = {
        collapse_newlines: st.oai_settings.collapse_newlines,
        pin_examples: st.oai_settings.pin_examples,
        persona_description: cases.persona.description,
        persona_description_position: cases.persona.position,
    };
    st.extension_prompts = structuredClone(one.extension_prompts ?? {});

    const card = { ...cases.card, ...(one.card ?? {}) };
    st.fields = {
        description: baseChatReplace(card.description.trim()),
        personality: baseChatReplace(card.personality.trim()),
        scenario: baseChatReplace(card.scenario.trim()),
        persona: baseChatReplace(cases.persona.description.trim()),
        mesExamples: baseChatReplace(card.mes_example.trim()),
        system: st.oai_settings.prefer_character_prompt ? baseChatReplace(card.system_prompt.trim()) : '',
        jailbreak: st.oai_settings.prefer_character_jailbreak ? baseChatReplace(card.post_history_instructions.trim()) : '',
    };

    const preset = {
        prompts: [...cases.preset.prompts, ...(one.extra_prompts ?? [])],
        prompt_order: [{
            character_id: ORDER_CHARACTER,
            order: [...cases.preset.order, ...(one.extra_order ?? [])],
        }],
    };
    st.promptManager = new PromptManager(preset);

    const coreChat = one.chat.filter(x => !x.is_system);
    const worldInfo = one.world_info ?? { before: [], after: [] };

    return prepareOpenAIMessages({
        type: one.type ?? 'normal',
        quietPrompt: substituteParams(one.quiet_prompt ?? ''),
        charDescription: st.fields.description,
        charPersonality: st.fields.personality,
        scenario: st.fields.scenario,
        worldInfoBefore: worldInfo.before.join('\n'),
        worldInfoAfter: worldInfo.after.join('\n'),
        systemPromptOverride: st.fields.system,
        jailbreakPromptOverride: st.fields.jailbreak,
        messages: setOpenAIMessages(coreChat),
        messageExamples: setOpenAIMessageExamples(parseMesExamples(st.fields.mesExamples)),
    });
}

for (const one of cases.cases) {
    const recorded = record(one);
    const path = join(here, `${one.label}.json`);
    writeFileSync(path, `${JSON.stringify(recorded, null, 4)}\n`, 'utf8');
    console.log(`${one.label}.json: ${recorded.chat.length} messages, exceeded ${recorded.exceeded}`);
}
