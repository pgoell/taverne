use taverne::extensions::script::commands::registry;

#[test]
fn every_command_declares_the_named_arguments_its_action_reads() {
    let registry = registry();
    for name in registry.names() {
        let command = registry.look_up(name).unwrap();
        let mut expected = arguments(command.name());
        let mut declared: Vec<_> = command.named.iter().map(|arg| arg.name).collect();
        expected.sort_unstable();
        declared.sort_unstable();
        assert_eq!(declared, expected, "/{name}");
    }
}

fn arguments(command: &str) -> Vec<&'static str> {
    let names = match command {
        "abort" => "quiet",
        "if" => "left right rule else a b first second x y",
        "while" => "left right rule guard a b first second x y",
        "times" => "guard",
        "rand" => "from to round",
        "substr" => "start end",
        "replace" => "pattern replacer mode",
        "test" | "match" => "pattern",
        "fuzzy" => "list threshold mode",
        "sort" => "keysort",
        "array-wrap" => "stringify",
        "let" => "key",
        "var" => "key index as",
        "pass" | "delay" | "run" | "add" | "sub" | "mul" | "div" | "mod" | "pow" => "",
        "min" | "max" | "abs" | "sqrt" | "round" | "sin" | "cos" | "log" | "upper" => "",
        "lower" | "trimstart" | "trimend" | "len" | "array-unwrap" | "qr-arg" => "",
        "closure-serialize" | "closure-deserialize" => "",

        "send" | "sys" => "name compact at return",
        "sendas" => "name avatar compact at return",
        "comment" => "compact at return",
        "messages" => "names hidden role",
        "message-role" | "message-name" => "at",
        "hide" | "unhide" => "name",
        "addswipe" => "switch",
        "setvar" | "setglobalvar" => "key name index as",
        "getvar" | "getglobalvar" => "key index",
        "addvar" | "addglobalvar" => "key name",
        "listvar" => "scope return",
        "branch-create" | "checkpoint-create" | "checkpoint-get" => "mesId",
        "checkpoint-list" => "links",
        "sysname" | "cut" | "delname" | "delswipe" | "incvar" | "incglobalvar" | "decvar"
        | "decglobalvar" | "flushvar" | "flushglobalvar" | "getchatname" | "renamechat"
        | "forcesave" | "reroll-pick" | "checkpoint-parent" => "",

        "trigger" | "continue" | "regenerate" | "impersonate" => "await",
        "gen" => "name length stop trim lock",
        "ask" => "name stop",
        "sysgen" => "name length stop trim compact return",
        "genraw" => "system prefill length stop trim",
        "profile-genstream" => "system profile length stop reasoning onComplete",
        "translate" => "target",
        "caption" => "prompt url mesId",
        "stop" | "imagine" | "summarize" | "expression-classify" | "expression-list" => "",
        "expression-fallback" => "",

        "char-find" => "tag",
        "char-get" => "char field",
        "char-create" => "",
        "char-update" => "char",
        "char-duplicate" => "char",
        "char-delete" => "char deleteChats",
        "rename-char" => "chats",
        "tag-add" | "tag-remove" | "tag-exists" | "tag-list" => "name",
        "tag-import" => "char name mode",
        "member-add" | "member-remove" | "member-enable" | "member-disable" | "member-up"
        | "member-down" | "member-count" => "group",
        "member-get" => "group field",
        "persona-create" => "select",
        "persona-update" => "persona",
        "persona-get" => "persona field",
        "persona-delete" => "persona",
        "persona-duplicate" => "persona select",
        "persona-set" => "mode",
        "persona-lock" => "type",
        "persona-sync" => "from",
        "world" => "state",
        "getglobalbooks" => "",
        "getchatbook" | "getpersonabook" => "name create",
        "getcharbook" => "name type create",
        "createentry" => "file key",
        "findentry" | "getentryfield" => "file field",
        "setentryfield" => "file field uid",
        "wi-set-timed-effect" => "file uid effect",
        "wi-get-timed-effect" => "file effect format",

        "instruct" | "sysprompt" => "forceGet",
        "start-reply-with" | "stop-strings" => "force",
        "getpromptentry" => "identifier name return",
        "setpromptentry" => "identifier name",
        "secret-write" => "key empty label",
        "secret-id" | "secret-delete" => "key",
        "secret-rename" => "key id",
        "regex" => "name",
        "regex-toggle" => "state",
        "reasoning-set" => "at",
        "reasoning-parse" => "strict return",
        "reasoning-format" => "reasoning",
        "tools-register" => "name description parameters displayName stealth shouldRegister",
        "tools-invoke" => "parameters",
        "db-list" => "source field",
        "db-get" | "db-delete" | "db-disable" | "db-enable" => "source",
        "db-add" => "source name",
        "db-update" => "source url name",
        "db-search" => "source threshold count return",
        "list-gallery" => "char group",
        "context" | "instruct-on" | "instruct-off" | "instruct-state" | "sysprompt-on" => "",
        "sysprompt-off" | "sysprompt-state" | "prompt-post-processing" | "api" => "",
        "api-url" | "model" | "preset" | "profile" | "profile-list" | "profile-create" => "",
        "profile-update" | "profile-get" | "regex-state" | "regex-preset" => "",
        "reasoning-get" | "reasoning-template" | "tools-list" | "tools-unregister" => "",
        "db-ingest" | "db-purge" | "vector-threshold" | "vector-query" => "",
        "vector-max-entries" | "vector-chats-state" | "vector-files-state" => "",
        "vector-worldinfo-state" => "",

        "import" => "from",
        "qr-get" | "qr-delete" | "qr-contextdel" | "qr-contextclear" => "set label id",
        "qr-contextadd" => "set label id chain",
        "qr-create" => "",
        "qr-update" => "id newlabel",
        "qr-set-create" | "qr-set-update" => "name nosend before inject",
        "qr-set" | "qr-set-on" | "qr-set-off" | "qr-chat-set" | "qr-chat-set-on"
        | "qr-chat-set-off" => "visible",
        "qr" | "qr-list" | "qr-set-list" | "qr-set-delete" => "",

        "bgcol" => "force name bg",
        "buttons" => "labels multiple",
        "chat-render" => "scroll",
        "css-var" => "varname to",
        "del" => "toolcalls",
        "echo" => {
            "
            title severity timeout extendedTimeout preventDuplicates awaitDismissal cssClass
            color escapeHtml onClick raw"
        }
        "input" => "default large wide okButton rows placeholder tooltip onSuccess onCancel",
        "loader-hide" | "loader-stop" => "handle",
        "loader-show" | "loader-wrap" => "blocking toast message title slug stopTooltip onStop",
        "pm-render" => "refresh",
        "popup" => "scroll large wide wider transparent okButton cancelButton result tooltip",
        "?" | "beep" | "chat-jump" | "chat-manager" | "chat-reload" | "checkpoint-exit"
        | "checkpoint-go" | "clipboard-get" | "clipboard-set" | "closechat" | "db" | "go"
        | "is-mobile" | "member-peek" | "pick-icon" | "reasoning-collapse" | "reasoning-expand"
        | "reasoning-toggle" | "setinput" | "show-gallery" | "theme" => "",
        _ => panic!("missing argument inventory for /{command}"),
    };
    let fields = match command {
        "char-create" | "char-update" => {
            "
            name description personality scenario firstMessage first_mes messageExamples mes_example
            creatorNotes creator_notes systemPrompt system_prompt postHistoryInstructions
            post_history_instructions creator characterVersion character_version tags talkativeness
            favorite fav world depthPrompt depth_prompt_prompt depthPromptDepth depth_prompt_depth
            depthPromptRole depth_prompt_role"
        }
        "persona-create" | "persona-update" => {
            "
            name description title descriptionPosition position descriptionDepth depth
            descriptionRole role lorebook"
        }
        "qr-create" | "qr-update" => {
            "
            set label icon title automationId automationid showlabel hidden startup user bot
            load new group generation"
        }
        _ => "",
    };
    names
        .split_whitespace()
        .chain(fields.split_whitespace())
        .collect()
}
