use super::handlebars::{Block, Node};

/// Applies Handlebars' whitespace control to a parsed template: the `~` that a
/// tag may carry, and the lines that hold nothing but a block, `{{else}}` or
/// comment tag, which Handlebars drops whole.
///
/// This follows `WhitespaceControl` in Handlebars 4.7.9
/// (`lib/handlebars/compiler/whitespace-control.js`), down to which text node
/// each flag reaches and to the regular expressions that test it, because the
/// blank lines of a multi-line story string come out of those details.
pub(super) fn apply(nodes: &mut [Node]) {
    let mut root_seen = false;
    program(nodes, &mut root_seen);
}

/// The strips a node asks its surroundings for. `open` and `close` are the
/// node's own `~`; the three standalone flags say only that the node could
/// stand alone, which the body it sits in decides.
#[derive(Clone, Copy, Default)]
struct Strips {
    open: bool,
    close: bool,
    open_standalone: bool,
    close_standalone: bool,
    inline_standalone: bool,
}

fn program(nodes: &mut [Node], root_seen: &mut bool) {
    let is_root = !*root_seen;
    *root_seen = true;
    for at in 0..nodes.len() {
        let Some(strips) = visit(&mut nodes[at], root_seen) else {
            continue;
        };
        let prev_blank = is_prev_whitespace(nodes, Some(at), is_root);
        let next_blank = is_next_whitespace(nodes, Some(at), is_root);
        if strips.close {
            omit_right(nodes, Some(at), true);
        }
        if strips.open {
            omit_left(nodes, Some(at), true);
        }
        if strips.inline_standalone && prev_blank && next_blank {
            omit_right(nodes, Some(at), false);
            omit_left(nodes, Some(at), false);
        }
        if strips.open_standalone && prev_blank {
            if let Node::Block(block) = &mut nodes[at] {
                omit_right(&mut block.program, None, false);
            }
            omit_left(nodes, Some(at), false);
        }
        if strips.close_standalone && next_blank {
            omit_right(nodes, Some(at), false);
            if let Node::Block(block) = &mut nodes[at] {
                let last = block.inverse.as_mut().unwrap_or(&mut block.program);
                omit_left(last, None, false);
            }
        }
    }
}

fn visit(node: &mut Node, root_seen: &mut bool) -> Option<Strips> {
    match node {
        Node::Text(_) => None,
        Node::Field { strip, .. } | Node::Trim { strip } => Some(Strips {
            open: strip.left,
            close: strip.right,
            ..Strips::default()
        }),
        Node::Comment { strip } => Some(Strips {
            open: strip.left,
            close: strip.right,
            inline_standalone: true,
            ..Strips::default()
        }),
        Node::Block(block) => Some(block_strips(block, root_seen)),
    }
}

fn block_strips(block: &mut Block, root_seen: &mut bool) -> Strips {
    program(&mut block.program, root_seen);
    if let Some(inverse) = &mut block.inverse {
        program(inverse, root_seen);
    }

    let strips = Strips {
        open: block.open.left,
        close: block.close.right,
        open_standalone: is_next_whitespace(&block.program, None, false),
        close_standalone: is_prev_whitespace(
            block.inverse.as_deref().unwrap_or(&block.program),
            None,
            false,
        ),
        inline_standalone: false,
    };

    if block.open.right {
        omit_right(&mut block.program, None, true);
    }
    match &mut block.inverse {
        None => {
            if block.close.left {
                omit_left(&mut block.program, None, true);
            }
        }
        Some(inverse) => {
            if block.between.left {
                omit_left(&mut block.program, None, true);
            }
            if block.between.right {
                omit_right(inverse, None, true);
            }
            if block.close.left {
                omit_left(inverse, None, true);
            }
            if is_prev_whitespace(&block.program, None, false)
                && is_next_whitespace(inverse, None, false)
            {
                omit_left(&mut block.program, None, false);
                omit_right(inverse, None, false);
            }
        }
    }
    strips
}

/// Whether the text before `index` ends a line, so that a tag there is the
/// only thing on its line. `None` asks about the end of `nodes`.
fn is_prev_whitespace(nodes: &[Node], index: Option<usize>, is_root: bool) -> bool {
    let at = index.unwrap_or(nodes.len());
    let Some(prev) = at.checked_sub(1).and_then(|before| nodes.get(before)) else {
        return is_root;
    };
    let Node::Text(text) = prev else {
        return false;
    };
    let first = at
        .checked_sub(2)
        .and_then(|before| nodes.get(before))
        .is_none()
        && is_root;
    blank_after_newline(&text.original) || (first && blank(&text.original))
}

/// Whether the text after `index` starts a new line. `None` asks about the
/// start of `nodes`.
fn is_next_whitespace(nodes: &[Node], index: Option<usize>, is_root: bool) -> bool {
    let at = index.map_or(0, |before| before + 1);
    let Some(next) = nodes.get(at) else {
        return is_root;
    };
    let Node::Text(text) = next else {
        return false;
    };
    let last = nodes.get(at + 1).is_none() && is_root;
    blank_before_newline(&text.original) || (last && blank(&text.original))
}

fn blank(text: &str) -> bool {
    text.chars().all(|found| found.is_ascii_whitespace())
}

fn blank_after_newline(text: &str) -> bool {
    text.rfind('\n').is_some_and(|at| blank(&text[at + 1..]))
}

fn blank_before_newline(text: &str) -> bool {
    text.find('\n').is_some_and(|at| blank(&text[..at]))
}

fn omit_right(nodes: &mut [Node], index: Option<usize>, multiple: bool) {
    let at = index.map_or(0, |before| before + 1);
    let Some(Node::Text(text)) = nodes.get_mut(at) else {
        return;
    };
    if !multiple && text.right_stripped {
        return;
    }
    let kept = if multiple {
        text.value.trim_start_matches(char::is_whitespace)
    } else {
        let rest = text.value.trim_start_matches([' ', '\t']);
        let rest = rest.strip_prefix('\r').unwrap_or(rest);
        rest.strip_prefix('\n').unwrap_or(rest)
    }
    .to_owned();
    text.right_stripped = kept != text.value;
    text.value = kept;
}

fn omit_left(nodes: &mut [Node], index: Option<usize>, multiple: bool) {
    let at = match index {
        Some(before) => before.checked_sub(1),
        None => nodes.len().checked_sub(1),
    };
    let Some(Node::Text(text)) = at.and_then(|before| nodes.get_mut(before)) else {
        return;
    };
    if !multiple && text.left_stripped {
        return;
    }
    let kept = if multiple {
        text.value.trim_end_matches(char::is_whitespace)
    } else {
        text.value.trim_end_matches([' ', '\t'])
    }
    .to_owned();
    text.left_stripped = kept != text.value;
    text.value = kept;
}
