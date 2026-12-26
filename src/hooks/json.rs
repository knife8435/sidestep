//! Hook edits retain original member and value ranges. Reading numbers as
//! tokens keeps external settings (even very large integers) byte-for-byte.
use super::{Result, BAD_JSON, TOO_LARGE};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Node {
    pub kind: u8,
    pub text: String,
    pub items: Vec<Node>,
    pub added: Vec<String>,
    pub removed: bool,
    name: String,
    member: usize,
    start: usize,
    end: usize,
}

impl Node {
    pub fn parse(source: &str) -> Result<Self> {
        let mut reader = Reader {
            source,
            pos: 0,
            count: 0,
        };
        reader.space();
        let root = reader.value(0)?;
        reader.space();
        if reader.pos != source.len() {
            return Err(BAD_JSON.into());
        }
        Ok(root)
    }

    pub fn field(&self, name: &str) -> Option<&Node> {
        self.items.iter().find(|child| child.name == name)
    }

    pub fn field_mut(&mut self, name: &str) -> Option<&mut Node> {
        self.items.iter_mut().find(|child| child.name == name)
    }

    pub fn string(&self, value: &str) -> bool {
        self.kind == b'"' && self.text == value
    }

    pub fn empty(&self) -> bool {
        self.added.is_empty() && self.items.iter().all(|item| item.removed)
    }

    pub fn render(&self, source: &str) -> String {
        let mut out = String::with_capacity(source.len() + 1024);
        out.push_str(&source[..self.start]);
        self.write(&mut out, source);
        out.push_str(&source[self.end..]);
        out
    }

    fn write(&self, dest: &mut String, source: &str) {
        if !matches!(self.kind, b'[' | b'{') {
            dest.push_str(&source[self.start..self.end]);
            return;
        }
        dest.push(self.kind as char);
        let mut prev = self.start + 1;
        let mut leading =
            &source[prev..self.items.first().map_or(self.end - 1, |item| item.member)];
        let mut first = true;
        for item in &self.items {
            if !item.removed {
                dest.push_str(if first {
                    leading
                } else {
                    &source[prev..item.member]
                });
                dest.push_str(&source[item.member..item.start]);
                item.write(dest, source);
                first = false;
            }
            prev = item.end;
        }
        let mut indent = "";
        if self.items.is_empty() && !self.added.is_empty() {
            if leading.contains('\n') {
                indent = if source.contains("\n\t") { "\t" } else { "  " };
            } else {
                leading = "";
            }
        }
        for extra in &self.added {
            if !first {
                dest.push(',');
            }
            dest.push_str(leading);
            dest.push_str(indent);
            dest.push_str(extra);
            first = false;
        }
        dest.push_str(&source[prev..self.end]);
    }
}

struct Reader<'a> {
    source: &'a str,
    pos: usize,
    count: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.pos).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\r' | b'\n' | b'\t')) {
            self.pos += 1;
        }
    }

    fn take(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn need(&mut self, expected: u8) -> Result<()> {
        if self.take(expected) {
            Ok(())
        } else {
            Err(BAD_JSON.into())
        }
    }

    fn string(&mut self) -> Result<String> {
        let start = self.pos;
        self.need(b'"')?;
        while let Some(next) = self.peek() {
            self.pos += 1;
            match next {
                b'"' => {
                    // Decode escapes before duplicate-key and ownership checks.
                    return serde_json::from_str(&self.source[start..self.pos])
                        .map_err(|_| BAD_JSON.into());
                }
                b'\\' => self.pos += 1,
                _ => (),
            }
        }
        Err(BAD_JSON.into())
    }

    fn digits(&mut self) -> Result<()> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == start {
            Err(BAD_JSON.into())
        } else {
            Ok(())
        }
    }

    fn number(&mut self) -> Result<()> {
        self.take(b'-');
        if !self.take(b'0') {
            self.digits()?;
        }
        if self.take(b'.') {
            self.digits()?;
        }
        if self.take(b'e') || self.take(b'E') {
            if !self.take(b'-') {
                self.take(b'+');
            }
            self.digits()?;
        }
        Ok(())
    }

    fn value(&mut self, depth: usize) -> Result<Node> {
        self.count += 1;
        if depth > 64 || self.count > 100_000 {
            return Err(TOO_LARGE.into());
        }
        let mut node = Node {
            kind: self.peek().ok_or(BAD_JSON)?,
            member: self.pos,
            start: self.pos,
            ..Default::default()
        };
        match node.kind {
            b'{' | b'[' => {
                let object = node.kind == b'{';
                let close = if object { b'}' } else { b']' };
                let mut names = HashSet::new();
                self.pos += 1;
                self.space();
                if !self.take(close) {
                    loop {
                        let begin = self.pos;
                        let mut name = String::new();
                        if object {
                            name = self.string()?;
                            if !names.insert(name.clone()) {
                                return Err(BAD_JSON.into());
                            }
                            self.space();
                            self.need(b':')?;
                            self.space();
                        }
                        let mut child = self.value(depth + 1)?;
                        child.member = begin;
                        child.name = name;
                        node.items.push(child);
                        self.space();
                        if self.take(close) {
                            break;
                        }
                        self.need(b',')?;
                        self.space();
                    }
                }
            }
            b'"' => node.text = self.string()?,
            b't' | b'f' | b'n' => {
                let literal = match node.kind {
                    b't' => "true",
                    b'f' => "false",
                    _ => "null",
                };
                for b in literal.bytes() {
                    self.need(b)?;
                }
            }
            _ => {
                self.number()?;
                node.text = self.source[node.start..self.pos].into();
                node.kind = b'#';
            }
        }
        node.end = self.pos;
        Ok(node)
    }
}
