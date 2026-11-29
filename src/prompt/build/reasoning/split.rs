use super::template::Template;

/// A stretch of the reply, as the split hands it on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Piece {
    Text(String),
    Reasoning(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    /// Nothing but what may still turn out to be the prefix has arrived.
    Start,
    /// Inside the markers.
    Thinking,
    /// Past the suffix, before the answer's first visible character.
    After,
    /// The rest is the answer as it arrives.
    Answer,
}

/// Splits reasoning a reply marks with a template's prefix and suffix out of
/// its text, piece by piece as the reply streams in, wherever the pieces are
/// cut.
///
/// The reasoning must open the reply, behind nothing but whitespace, as the
/// strict `parseReasoningFromString` of `reasoning.js` has it. The reasoning
/// and the answer after it come out trimmed, as that function trims them; a
/// reply that opens no reasoning comes out as it arrived. A reply that ends
/// before the suffix is reasoning to its end, as SillyTavern shows one that
/// is cut off while it thinks.
#[derive(Clone, Debug)]
pub struct Split {
    prefix: String,
    suffix: String,
    state: State,
    held: String,
    begun: bool,
}

impl Split {
    /// A split by `template`'s markers, or `None` when it lacks either, which
    /// leaves nothing to split by.
    #[must_use]
    pub fn new(template: &Template) -> Option<Self> {
        (!template.prefix.is_empty() && !template.suffix.is_empty()).then(|| Self {
            prefix: template.prefix.clone(),
            suffix: template.suffix.clone(),
            state: State::Start,
            held: String::new(),
            begun: false,
        })
    }

    /// A split for a reply that goes on with reasoning the prompt left open,
    /// as continuing a message that holds reasoning and no text does.
    #[must_use]
    pub fn thinking(template: &Template) -> Option<Self> {
        Self::new(template).map(|split| Self {
            state: State::Thinking,
            begun: true,
            ..split
        })
    }

    /// Whether nothing has gone through yet.
    #[must_use]
    pub fn untouched(&self) -> bool {
        self.state == State::Start && self.held.is_empty()
    }

    /// The pieces `chunk` lets out. Text that could still be the start of a
    /// marker, or whitespace that trimming may drop, is held for the next
    /// chunk.
    pub fn push(&mut self, chunk: &str) -> Vec<Piece> {
        let mut out = Vec::new();
        self.held.push_str(chunk);
        loop {
            let before = self.state;
            self.step(&mut out);
            if self.state == before || self.held.is_empty() {
                break;
            }
        }
        out
    }

    /// What is still held, now the reply has ended.
    pub fn finish(&mut self) -> Vec<Piece> {
        let held = std::mem::take(&mut self.held);
        let piece = match self.state {
            State::Start => Piece::Text(held),
            State::Thinking => Piece::Reasoning(lead(&mut self.begun, held.trim_end())),
            State::After | State::Answer => Piece::Text(held),
        };
        match piece {
            Piece::Text(text) | Piece::Reasoning(text) if text.is_empty() => Vec::new(),
            piece => vec![piece],
        }
    }

    fn step(&mut self, out: &mut Vec<Piece>) {
        match self.state {
            State::Start => self.start(out),
            State::Thinking => self.think(out),
            State::After => {
                let trimmed = self.held.trim_start();
                if !trimmed.is_empty() {
                    self.held = trimmed.to_owned();
                    self.state = State::Answer;
                } else {
                    self.held.clear();
                }
            }
            State::Answer => out.push(Piece::Text(std::mem::take(&mut self.held))),
        }
    }

    fn start(&mut self, out: &mut Vec<Piece>) {
        let openings = [self.held.as_str(), self.held.trim_start()];
        if let Some(rest) = openings
            .iter()
            .find_map(|opening| opening.strip_prefix(&self.prefix))
        {
            self.held = rest.to_owned();
            self.state = State::Thinking;
        } else if !openings
            .iter()
            .any(|opening| self.prefix.starts_with(opening))
        {
            out.push(Piece::Text(std::mem::take(&mut self.held)));
            self.state = State::Answer;
        }
    }

    fn think(&mut self, out: &mut Vec<Piece>) {
        if let Some(at) = self.held.find(&self.suffix) {
            let reasoning = lead(&mut self.begun, self.held[..at].trim_end());
            if !reasoning.is_empty() {
                out.push(Piece::Reasoning(reasoning));
            }
            self.held = self.held[at + self.suffix.len()..].to_owned();
            self.state = State::After;
            return;
        }
        let tail = (1..self.suffix.len())
            .rev()
            .filter(|&cut| self.suffix.is_char_boundary(cut))
            .find(|&cut| self.held.ends_with(&self.suffix[..cut]))
            .unwrap_or(0);
        let open = self.held.len() - tail;
        let ready = self.held[..open].trim_end().len();
        let reasoning = lead(&mut self.begun, &self.held[..ready]);
        self.held = self.held[ready..].to_owned();
        if !reasoning.is_empty() {
            out.push(Piece::Reasoning(reasoning));
        }
    }
}

/// `text` without the whitespace that opens the reasoning, which trimming
/// drops, until the reasoning has `begun`.
fn lead(begun: &mut bool, text: &str) -> String {
    let text = if *begun { text } else { text.trim_start() };
    *begun |= !text.is_empty();
    text.to_owned()
}
