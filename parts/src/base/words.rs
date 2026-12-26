//! 表示言語（FD-11）。言葉は英語と日本語を組で持つ

pub type Word = [&'static str; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Ja,
}
impl Lang {
    pub fn of(self, word: Word) -> &'static str {
        word[self as usize]
    }
}

/// どちらの言語でも同じ言葉
pub const fn same(text: &'static str) -> Word {
    [text, text]
}
