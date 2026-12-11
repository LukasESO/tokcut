//! A small, deterministic, offline token-count estimation heuristic.

/// A pluggable token counter.
pub trait TokenCounter: Send + Sync {
    /// Returns an estimated token count for the provided text.
    fn count_tokens(&self, text: &str) -> usize;
}

/// The built-in offline heuristic counter.
///
/// It groups natural-language-like words into roughly four-character pieces,
/// splits common code identifier boundaries, and counts punctuation/operator
/// runs separately. Its results are useful for budgeting but are not exact
/// `cl100k_base`, `o200k_base`, or model tokenizer counts.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultTokenCounter;

impl TokenCounter for DefaultTokenCounter {
    fn count_tokens(&self, text: &str) -> usize {
        let mut total = 0usize;
        let mut word = Vec::new();
        let mut symbols = Vec::new();

        let flush_word = |word: &mut Vec<char>, total: &mut usize| {
            if !word.is_empty() {
                *total += word.len().div_ceil(4);
                word.clear();
            }
        };
        let flush_symbols = |symbols: &mut Vec<char>, total: &mut usize| {
            if !symbols.is_empty() {
                *total += symbols.len().div_ceil(2);
                symbols.clear();
            }
        };

        let chars: Vec<char> = text.chars().collect();
        for (index, ch) in chars.iter().copied().enumerate() {
            if ch.is_alphanumeric() {
                flush_symbols(&mut symbols, &mut total);
                let previous = index.checked_sub(1).and_then(|i| chars.get(i)).copied();
                let next = chars.get(index + 1).copied();
                let camel_boundary = previous.is_some_and(|p| {
                    (p.is_lowercase() && ch.is_uppercase())
                        || (p.is_uppercase()
                            && ch.is_uppercase()
                            && next.is_some_and(char::is_lowercase))
                });
                if camel_boundary {
                    flush_word(&mut word, &mut total);
                }
                word.push(ch);
            } else if ch.is_whitespace() || ch == '_' {
                flush_word(&mut word, &mut total);
                flush_symbols(&mut symbols, &mut total);
            } else {
                flush_word(&mut word, &mut total);
                if !is_operator(ch) {
                    flush_symbols(&mut symbols, &mut total);
                    total += 1;
                } else {
                    symbols.push(ch);
                }
            }
        }

        flush_word(&mut word, &mut total);
        flush_symbols(&mut symbols, &mut total);
        total
    }
}

impl DefaultTokenCounter {
    /// Creates the built-in offline heuristic counter.
    pub fn new() -> Self {
        Self
    }
}

/// Estimates tokens using the built-in offline heuristic.
///
/// This function does not download data or call external services.
pub fn estimate_tokens(text: &str) -> usize {
    DefaultTokenCounter.count_tokens(text)
}

fn is_operator(ch: char) -> bool {
    matches!(
        ch,
        '+' | '-'
            | '*'
            | '/'
            | '%'
            | '='
            | '<'
            | '>'
            | '!'
            | '&'
            | '|'
            | '^'
            | '~'
            | '?'
            | ':'
            | '.'
            | '$'
            | '@'
    )
}
