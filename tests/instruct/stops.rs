use taverne::prompt::macros::context::variables::Variables;

use crate::{context, preset, report};

/// One recorded stop string list: the preset, the keys written over it, and
/// what SillyTavern 1.19.0's `getInstructStoppingSequences` returned for it
/// with the context template's own stop strings left out.
struct Stops {
    shows: &'static str,
    preset: &'static str,
    patch: &'static str,
    want: &'static [&'static str],
}

#[test]
fn stop_strings_come_out_as_sillytavern_wrote_them() {
    let context = context();
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|case| {
            let got =
                preset(case.preset, case.patch).stop_sequences(&context, &mut Variables::default());
            (got != case.want).then(|| {
                format!(
                    "{} ({}{})\n  want {:?}\n  got  {:?}",
                    case.shows, case.preset, case.patch, case.want, got,
                )
            })
        })
        .collect();
    report(wrong, CASES.len());
}

/// Recorded the same way as the message table in `format.rs`. Every preset
/// SillyTavern 1.19.0 ships has a row.
const CASES: &[Stops] = &[
    Stops {
        shows: "every sequence of Adventure",
        preset: "Adventure",
        patch: "",
        want: &[],
    },
    Stops {
        shows: "every sequence of Alpaca",
        preset: "Alpaca",
        patch: "",
        want: &["\n### Instruction:", "\n### Response:", "\n### Input:"],
    },
    Stops {
        shows: "every sequence of Alpaca-Single-Turn",
        preset: "Alpaca-Single-Turn",
        patch: "",
        want: &["\n<START OF CHAT>", "\n### Response:"],
    },
    Stops {
        shows: "every sequence of ChatML",
        preset: "ChatML",
        patch: "",
        want: &[
            "\n<|im_end|>",
            "\n<|im_start|>user",
            "\n<|im_start|>assistant",
            "\n<|im_start|>system",
        ],
    },
    Stops {
        shows: "every sequence of ChatML-Names",
        preset: "ChatML-Names",
        patch: "",
        want: &[
            "\n<|im_end|>",
            "\n<|im_start|>Ada",
            "\n<|im_start|>Bob",
            "\n<|im_start|>system",
        ],
    },
    Stops {
        shows: "every sequence of Command R",
        preset: "Command R",
        patch: "",
        want: &[
            "<|END_OF_TURN_TOKEN|>",
            "<|START_OF_TURN_TOKEN|><|USER_TOKEN|>",
            "<|START_OF_TURN_TOKEN|><|CHATBOT_TOKEN|>",
            "<|START_OF_TURN_TOKEN|><|SYSTEM_TOKEN|>",
        ],
    },
    Stops {
        shows: "every sequence of DeepSeek-V2.5",
        preset: "DeepSeek-V2.5",
        patch: "",
        want: &["<｜User｜>", "<｜Assistant｜>"],
    },
    Stops {
        shows: "every sequence of Dots1",
        preset: "Dots1",
        patch: "",
        want: &[
            "\n<|endofresponse|>",
            "\n<|userprompt|>",
            "\n<|response|>",
            "\n<|system|>",
        ],
    },
    Stops {
        shows: "every sequence of GLM-4",
        preset: "GLM-4",
        patch: "",
        want: &["<|user|>", "<|assistant|>"],
    },
    Stops {
        shows: "every sequence of Gemma 2",
        preset: "Gemma 2",
        patch: "",
        want: &[
            "\n<end_of_turn>",
            "\n<start_of_turn>user",
            "\n<start_of_turn>model",
            "\n<start_of_turn>system",
        ],
    },
    Stops {
        shows: "every sequence of Gemma 4",
        preset: "Gemma 4",
        patch: "",
        want: &["<turn|>", "<|turn>user", "<|turn>model", "<|turn>system"],
    },
    Stops {
        shows: "every sequence of Koala",
        preset: "Koala",
        patch: "",
        want: &["USER: ", "GPT: "],
    },
    Stops {
        shows: "every sequence of KoboldAI",
        preset: "KoboldAI",
        patch: "",
        want: &["{{[INPUT]}}", "{{[OUTPUT]}}", "{{[SYSTEM]}}"],
    },
    Stops {
        shows: "every sequence of Libra-32B",
        preset: "Libra-32B",
        patch: "",
        want: &["\n### Response:"],
    },
    Stops {
        shows: "every sequence of Lightning 1.1",
        preset: "Lightning 1.1",
        patch: "",
        want: &[
            "\n### Instruction:",
            "\n### Response:",
            "\n### Response: (length = unlimited)",
        ],
    },
    Stops {
        shows: "every sequence of Llama 2 Chat",
        preset: "Llama 2 Chat",
        patch: "",
        want: &["[INST] "],
    },
    Stops {
        shows: "every sequence of Llama 3 Instruct",
        preset: "Llama 3 Instruct",
        patch: "",
        want: &[
            "<|eot_id|>",
            "<|start_header_id|>user<|end_header_id|>",
            "<|start_header_id|>assistant<|end_header_id|>",
            "<|start_header_id|>system<|end_header_id|>",
        ],
    },
    Stops {
        shows: "every sequence of Llama 4 Instruct",
        preset: "Llama 4 Instruct",
        patch: "",
        want: &[
            "<|eot|>",
            "<|header_start|>user<|header_end|>",
            "<|header_start|>assistant<|header_end|>",
            "<|header_start|>system<|header_end|>",
        ],
    },
    Stops {
        shows: "every sequence of Llama-3-Instruct-Names",
        preset: "Llama-3-Instruct-Names",
        patch: "",
        want: &[
            "<|eot_id|>",
            "<|start_header_id|>Ada<|end_header_id|>",
            "<|start_header_id|>Bob<|end_header_id|>",
            "<|start_header_id|>system<|end_header_id|>",
        ],
    },
    Stops {
        shows: "every sequence of Metharme",
        preset: "Metharme",
        patch: "",
        want: &["</s>", "<|user|>", "<|model|>"],
    },
    Stops {
        shows: "every sequence of Mistral V1",
        preset: "Mistral V1",
        patch: "",
        want: &[" [INST] ", " [/INST] ", " [/INST]"],
    },
    Stops {
        shows: "every sequence of Mistral V2 & V3",
        preset: "Mistral V2 & V3",
        patch: "",
        want: &["[INST] ", "[/INST] ", "[/INST]"],
    },
    Stops {
        shows: "every sequence of Mistral V3-Tekken",
        preset: "Mistral V3-Tekken",
        patch: "",
        want: &["[INST]", "[/INST]"],
    },
    Stops {
        shows: "every sequence of Mistral V7",
        preset: "Mistral V7",
        patch: "",
        want: &["</s>", "[INST] ", "[SYSTEM_PROMPT] "],
    },
    Stops {
        shows: "every sequence of Mistral V7-Tekken",
        preset: "Mistral V7-Tekken",
        patch: "",
        want: &["</s>", "[INST]", "[SYSTEM_PROMPT]"],
    },
    Stops {
        shows: "every sequence of Moonshot AI",
        preset: "Moonshot AI",
        patch: "",
        want: &[
            "<|im_end|>",
            "<|im_user|>user<|im_middle|>",
            "<|im_assistant|>assistant<|im_middle|>",
            "<|im_system|>system<|im_middle|>",
        ],
    },
    Stops {
        shows: "every sequence of OpenAI Harmony",
        preset: "OpenAI Harmony",
        patch: "",
        want: &[
            "<|start|>user<|message|>",
            "<|start|>assistant<|channel|>final<|message|>",
            "<|start|>developer<|message|>",
        ],
    },
    Stops {
        shows: "every sequence of OpenAI Harmony (Thinking)",
        preset: "OpenAI Harmony (Thinking)",
        patch: "",
        want: &[],
    },
    Stops {
        shows: "every sequence of OpenOrca-OpenChat",
        preset: "OpenOrca-OpenChat",
        patch: "",
        want: &["User: ", "Assistant: "],
    },
    Stops {
        shows: "every sequence of Phi",
        preset: "Phi",
        patch: "",
        want: &["<|end|>", "<|user|>", "<|assistant|>", "<|system|>"],
    },
    Stops {
        shows: "every sequence of Story",
        preset: "Story",
        patch: "",
        want: &[],
    },
    Stops {
        shows: "every sequence of Synthia",
        preset: "Synthia",
        patch: "",
        want: &["USER: ", "ASSISTANT: ", "SYSTEM: "],
    },
    Stops {
        shows: "every sequence of Tulu",
        preset: "Tulu",
        patch: "",
        want: &["<|end_of_text|>", "<|user|>", "<|assistant|>", "<|system|>"],
    },
    Stops {
        shows: "every sequence of Vicuna 1.0",
        preset: "Vicuna 1.0",
        patch: "",
        want: &["\n### Human:", "\n### Assistant:"],
    },
    Stops {
        shows: "every sequence of Vicuna 1.1",
        preset: "Vicuna 1.1",
        patch: "",
        want: &["USER: ", "ASSISTANT: "],
    },
    Stops {
        shows: "every sequence of WizardLM",
        preset: "WizardLM",
        patch: "",
        want: &["\n### Response:"],
    },
    Stops {
        shows: "every sequence of WizardLM-13B",
        preset: "WizardLM-13B",
        patch: "",
        want: &["\nUSER: ", "\nASSISTANT: "],
    },
    Stops {
        shows: "every sequence of simple-proxy-for-tavern",
        preset: "simple-proxy-for-tavern",
        patch: "",
        want: &[
            "\n### Instruction:",
            "\n#### Ada:",
            "\n### Response:",
            "\n#### Bob:",
            "\n### Response (2 paragraphs, engaging, natural, authentic, descriptive, creative):",
        ],
    },
    Stops {
        shows: "wrap off adds no newline",
        preset: "ChatML",
        patch: "{\"wrap\":false}",
        want: &[
            "<|im_end|>",
            "<|im_start|>user",
            "<|im_start|>assistant",
            "<|im_start|>system",
        ],
    },
    Stops {
        shows: "only the stop sequence",
        preset: "ChatML",
        patch: "{\"sequences_as_stop_strings\":false}",
        want: &["\n<|im_end|>"],
    },
    Stops {
        shows: "macro on resolves the stop sequence",
        preset: "ChatML",
        patch: "{\"macro\":true,\"stop_sequence\":\"<|{{char}}|>\"}",
        want: &[
            "\n<|Bob|>",
            "\n<|im_start|>user",
            "\n<|im_start|>assistant",
            "\n<|im_start|>system",
        ],
    },
    Stops {
        shows: "macro off keeps the macro",
        preset: "ChatML",
        patch: "{\"macro\":false,\"stop_sequence\":\"<|{{char}}|>\"}",
        want: &[
            "\n<|{{char}}|>",
            "\n<|im_start|>user",
            "\n<|im_start|>assistant",
            "\n<|im_start|>system",
        ],
    },
    Stops {
        shows: "a multi-line sequence splits and dedupes",
        preset: "Llama 3 Instruct",
        patch: "{\"input_sequence\":\"a\\nb\",\"stop_sequence\":\"b\"}",
        want: &[
            "b",
            "a",
            "<|start_header_id|>assistant<|end_header_id|>",
            "<|start_header_id|>system<|end_header_id|>",
        ],
    },
    Stops {
        shows: "{{name}} becomes System in a stop string",
        preset: "Alpaca",
        patch: "{\"system_sequence\":\"{{name}} says\"}",
        want: &["\n### Instruction:", "\n### Response:", "\nSystem says"],
    },
    Stops {
        shows: "a whitespace-only sequence is no stop string",
        preset: "ChatML",
        patch: "{\"input_sequence\":\"   \",\"output_sequence\":\"\\n\"}",
        want: &["\n<|im_end|>", "\n<|im_start|>system"],
    },
];
