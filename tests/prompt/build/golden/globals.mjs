/**
 * The globals SillyTavern's modules keep, and the two things this recorder
 * stubs. Every copied function reads a global off `st` where SillyTavern reads
 * it off its own module, which is the one rename the copies carry.
 *
 * `substituteParams` stands in for the real one, which pulls in the whole
 * browser, and covers the macros `cases.json` uses. The tokenizer under
 * `tokenHandler` is the estimate taverne uses for a model it has no tokenizer
 * for; the arithmetic around it is SillyTavern's own, from
 * `/api/tokenizers/openai/count` in `src/endpoints/tokenizers.js` (998) less
 * the two that `countTokensOpenAIAsync` in `public/scripts/tokenizers.js`
 * (884) takes off again.
 */

export const extension_prompt_types = { NONE: -1, IN_PROMPT: 0, IN_CHAT: 1, BEFORE_PROMPT: 2 };
export const extension_prompt_roles = { SYSTEM: 0, USER: 1, ASSISTANT: 2 };
export const persona_description_positions = { IN_PROMPT: 0 };
export const system_message_types = { NARRATOR: 'narrator' };
export const INJECTION_POSITION = { RELATIVE: 0, ABSOLUTE: 1 };
export const MAX_INJECTION_DEPTH = 10000;
export const DEFAULT_ORDER = 100;
export const ORDER_CHARACTER = 100001;

/** What one case sets up: the names, the settings and the card's fields. */
export const st = {
    name1: '',
    name2: '',
    oai_settings: {},
    power_user: {},
    extension_prompts: {},
    promptManager: null,
    fields: {},
};

/** Stands in for `substituteParams`, for the macros `cases.json` uses. */
export function substituteParams(text, { original = null } = {}) {
    let used = false;
    return String(text ?? '')
        .replace(/{{original}}/gi, () => {
            const value = used ? '' : String(original ?? '');
            used = true;
            return typeof original === 'string' ? value : '{{original}}';
        })
        .replace(/{{user}}/gi, st.name1)
        .replace(/{{char}}/gi, st.name2)
        .replace(/{{charIfNotGroup}}/gi, st.name2)
        .replace(/{{description}}/gi, () => st.fields.description)
        .replace(/{{personality}}/gi, () => st.fields.personality)
        .replace(/{{scenario}}/gi, () => st.fields.scenario)
        .replace(/{{persona}}/gi, () => st.fields.persona);
}

/** The estimate taverne uses for a model it has no tokenizer for. */
function encode(text) {
    return Math.ceil((Buffer.byteLength(String(text ?? ''), 'utf8') * 110) / 335);
}

/** `/api/tokenizers/openai/count` for one message, less the client's 2. */
export const tokenHandler = {
    countAsync(message) {
        let tokens = 3;
        for (const [key, value] of Object.entries(message)) {
            tokens += encode(value);
            if (key === 'name') {
                tokens += 1;
            }
        }
        return tokens + 3 - 2;
    },
};
