/**
 * SillyTavern 1.19.0's own classes, copied in: `Prompt` (80),
 * `PromptCollection` (201) and the `PromptManager` methods this path reaches
 * of `public/scripts/PromptManager.js`, and `Message` (3511),
 * `MessageCollection` (3808) and `ChatCompletion` (3917) of
 * `public/scripts/openai.js`. A method no case reaches, and the UI, the
 * groups, the tools and the media are left out; `getChat` keeps each message's
 * identifier, which is what the prompt manager shows the user.
 */
import { DEFAULT_ORDER, ORDER_CHARACTER, substituteParams, tokenHandler } from './globals.mjs';

export class Prompt {
    constructor({ identifier, role, content, name, system_prompt, position, injection_depth, injection_position, forbid_overrides, extension, injection_order, injection_trigger } = {}) {
        this.identifier = identifier;
        this.role = role;
        this.content = content;
        this.name = name;
        this.system_prompt = system_prompt;
        this.position = position;
        this.injection_depth = injection_depth;
        this.injection_position = injection_position;
        this.forbid_overrides = forbid_overrides;
        this.extension = extension ?? false;
        this.injection_order = injection_order ?? DEFAULT_ORDER;
        this.injection_trigger = injection_trigger ?? [];
    }
}

export class PromptCollection {
    collection = [];
    overriddenPrompts = [];
    add(...prompts) {
        this.collection.push(...prompts);
    }
    set(prompt, position) {
        this.collection[position] = prompt;
    }
    get(identifier) {
        return this.collection.find(prompt => prompt.identifier === identifier);
    }
    index(identifier) {
        return this.collection.findIndex(prompt => prompt.identifier === identifier);
    }
    has(identifier) {
        return this.index(identifier) !== -1;
    }
    override(prompt, position) {
        this.set(prompt, position);
        this.overriddenPrompts.push(prompt.identifier);
    }
}

/** The `PromptManager` methods this path reaches, with no UI and no groups. */
export class PromptManager {
    constructor(preset) {
        this.serviceSettings = preset;
        this.activeCharacter = { id: ORDER_CHARACTER };
    }
    getPromptOrderForCharacter(character) {
        return !character ? [] : (this.serviceSettings.prompt_order.find(list => String(list.character_id) === String(character.id))?.order ?? []);
    }
    getPromptOrderEntry(character, identifier) {
        return this.getPromptOrderForCharacter(character).find(entry => entry.identifier === identifier) ?? null;
    }
    getPromptById(identifier) {
        return this.serviceSettings.prompts.find(item => item && item.identifier === identifier) ?? null;
    }
    isPromptDisabledForActiveCharacter(identifier) {
        const promptOrderEntry = this.getPromptOrderEntry(this.activeCharacter, identifier);
        if (promptOrderEntry) return !promptOrderEntry.enabled;
        return false;
    }
    preparePrompt(prompt, original = null) {
        const preparedPrompt = new Prompt(prompt);
        if (typeof original === 'string') {
            preparedPrompt.content = substituteParams(prompt.content, { original });
        } else {
            preparedPrompt.content = substituteParams(prompt.content);
        }
        return preparedPrompt;
    }
    shouldTrigger(prompt, generationType) {
        if (!Array.isArray(prompt?.injection_trigger)) return true;
        if (!prompt.injection_trigger.length) return true;
        return prompt.injection_trigger.includes(generationType);
    }
    getPromptCollection(generationType) {
        generationType = String(generationType || 'normal').toLowerCase().trim();
        const promptCollection = new PromptCollection();
        const promptOrder = this.getPromptOrderForCharacter(this.activeCharacter);

        promptOrder.forEach(entry => {
            const prompt = this.getPromptById(entry.identifier);
            const allowedTrigger = entry.enabled && this.shouldTrigger(prompt, generationType);

            if (!prompt) {
                return;
            }

            if (allowedTrigger) {
                promptCollection.add(this.preparePrompt(prompt));
            } else if (entry.identifier === 'main') {
                const replacementPrompt = structuredClone(prompt);
                replacementPrompt.content = '';
                promptCollection.add(this.preparePrompt(replacementPrompt));
            }
        });

        return promptCollection;
    }
    log() {}
}

export class Message {
    tokens = 0;
    name = undefined;
    constructor(role, content, identifier) {
        this.identifier = identifier;
        this.role = role || 'system';
        this.content = content;
    }
    static createAsync(role, content, identifier) {
        const message = new Message(role, content, identifier);
        if (typeof message.content === 'string' && message.content.length > 0) {
            message.tokens = tokenHandler.countAsync({ role: message.role, content: message.content });
        }
        return message;
    }
    static fromPromptAsync(prompt) {
        return Message.createAsync(prompt.role, prompt.content, prompt.identifier);
    }
    setName(name) {
        this.name = name;
        this.tokens = tokenHandler.countAsync({ role: this.role, content: this.content, name: this.name });
    }
    getTokens() {
        return this.tokens;
    }
}

export class MessageCollection {
    constructor(identifier, ...items) {
        this.collection = [...items];
        this.identifier = identifier;
    }
    getChat() {
        return this.collection.reduce((acc, message) => {
            if (message.content) {
                acc.push({
                    role: message.role,
                    content: message.content,
                    ...(message.name && { name: message.name }),
                    identifier: message.identifier,
                });
            }
            return acc;
        }, []);
    }
    add(item) {
        this.collection.push(item);
    }
    hasItemWithIdentifier(identifier) {
        return this.collection.some(message => message.identifier === identifier);
    }
    getTokens() {
        return this.collection.reduce((tokens, message) => tokens + message.getTokens(), 0);
    }
}

export class TokenBudgetExceededError extends Error {
    constructor(identifier) {
        super(identifier);
        this.identifier = identifier;
    }
}

export class ChatCompletion {
    constructor() {
        this.tokenBudget = 0;
        this.messages = new MessageCollection('root');
    }
    setTokenBudget(context, response) {
        this.tokenBudget = context - response;
    }
    add(collection, position = null) {
        this.checkTokenBudget(collection, collection.identifier);
        if (null !== position && -1 !== position) {
            this.messages.collection[position] = collection;
        } else {
            this.messages.collection.push(collection);
        }
        this.decreaseTokenBudgetBy(collection.getTokens());
        return this;
    }
    insertAtStart(message, identifier) {
        this.insert(message, identifier, 'start');
    }
    insertAtEnd(message, identifier) {
        this.insert(message, identifier, 'end');
    }
    insert(message, identifier, position = 'end') {
        this.checkTokenBudget(message, message.identifier);
        const index = this.findMessageIndex(identifier);
        if (message.content) {
            if ('start' === position) this.messages.collection[index].collection.unshift(message);
            else if ('end' === position) this.messages.collection[index].collection.push(message);
            else if (typeof position === 'number') this.messages.collection[index].collection.splice(position, 0, message);
            this.decreaseTokenBudgetBy(message.getTokens());
        }
    }
    canAfford(message) {
        return 0 <= this.tokenBudget - message.getTokens();
    }
    canAffordAll(messages) {
        return 0 <= this.tokenBudget - messages.reduce((total, message) => total + message.getTokens(), 0);
    }
    has(identifier) {
        return this.messages.hasItemWithIdentifier(identifier);
    }
    getChat() {
        const chat = [];
        for (let item of this.messages.collection) {
            if (item instanceof MessageCollection) {
                chat.push(...item.getChat());
            } else if (item instanceof Message && item.content) {
                chat.push({ role: item.role, content: item.content, ...(item.name ? { name: item.name } : {}), identifier: item.identifier });
            }
        }
        return chat;
    }
    checkTokenBudget(message, identifier) {
        if (!this.canAfford(message)) {
            throw new TokenBudgetExceededError(identifier);
        }
    }
    reserveBudget(message) {
        const tokens = typeof message === 'number' ? message : message.getTokens();
        this.decreaseTokenBudgetBy(tokens);
    }
    freeBudget(message) {
        this.increaseTokenBudgetBy(message.getTokens());
    }
    increaseTokenBudgetBy(tokens) {
        this.tokenBudget += tokens;
    }
    decreaseTokenBudgetBy(tokens) {
        this.tokenBudget -= tokens;
    }
    findMessageIndex(identifier) {
        const index = this.messages.collection.findIndex(item => item?.identifier === identifier);
        if (index < 0) {
            throw new Error(identifier);
        }
        return index;
    }
    setOverriddenPrompts() {}
    log() {}
}
