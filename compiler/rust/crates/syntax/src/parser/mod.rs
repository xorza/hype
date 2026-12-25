use alloc::vec::Vec;

use collections::{Id, index};

use crate::ast::Ast;
use crate::error::{Expected, SyntaxError, SyntaxErrorKind};
use crate::node::{
    Asyncness, EffectForm, Linkage, Mutability, Node, NodeId, NodeList, Safety, Shown, TestKind,
    Visibility,
};
use crate::parser::unclosed::Unclosed;
use crate::token::{TokenId, TokenKind as T};

mod expression;
mod unclosed;

/// One run over a text's tokens, which fills the tree it is given. Recursive descent, with a
/// Pratt loop for operators. It never fails: where no tree fits, it reports, leaves an `Error`
/// node and reads on from the next line end, closing bracket or item.
pub(crate) struct Parser<'a> {
    ast: &'a mut Ast,
    text: &'a str,
    /// The index of the token to read next. It stays on `Eof` once there.
    pos: u32,
    depth: u16,
    /// How tall each node built stands, itself counted: a row a node of the tree.
    heights: Vec<u16>,
    /// The children of the lists being built, the innermost list last.
    scratch: Vec<NodeId>,
    /// The token of the last error: a second one at the same token says nothing new.
    last_error: Option<u32>,
    /// Set once the nesting bound is passed: the rest of the text is not read, so what is
    /// missing from it is not reported either.
    is_abandoned: bool,
    /// The token after the last block that is an expression, an `if` or a `match` among them.
    block_end: u32,
    unclosed: Unclosed,
    limit: Limit,
    naming: Naming,
    /// Where the last item with a `{` that nothing closes was left.
    cut_at: Option<u32>,
}

/// Where what is read ends.
#[derive(Clone, Copy)]
struct Limit {
    /// The token that reads as `Eof`.
    at: u32,
    /// The first token at which an error is not reported: past a `{` that nothing closes, what
    /// stands in what is not known.
    sure_end: u32,
}

/// The words before a function's `fn`.
#[derive(Clone, Copy)]
struct Words {
    visibility: Visibility,
    asyncness: Asyncness,
    safety: Safety,
    linkage: Linkage,
    library: Option<TokenId>,
}

/// What stands before an item's first word: its documentation, its attributes, and where it is
/// there.
#[derive(Clone, Copy)]
pub(super) struct Marks {
    pub(super) docs: NodeList,
    pub(super) attributes: NodeList,
    /// The `@when(…)`.
    pub(super) when: Option<NodeId>,
}

/// What a `uses` list is written on, which says where it ends.
#[derive(Clone, Copy)]
pub(super) enum UsesOf {
    /// A function: its effects go on past every comma.
    Function,
    /// A function type, which may stand in a list: a comma is the effects' only before `impl`
    /// or `dyn`, so `f: fn() uses dyn Out, n: i32` is two parameters and
    /// `Box[fn() uses dyn Out, dyn Net]` one type.
    FnType,
}

/// What says whether a name that a pattern binds changes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Naming {
    /// A `mut` before it, or none: the pattern is no statement's.
    Pattern,
    /// The word before the brackets that it stands in.
    Covered(Mutability),
    /// The word before it, which it has.
    Each,
}

/// What stands between the braces of an `if` or a `for`.
#[derive(Clone, Copy)]
pub(super) enum Body {
    Statements,
    /// The members of a struct, under `comptime`.
    Members,
    /// The fields of a value of a struct or a variant, under `comptime`.
    Fields,
    /// The arms of a `match`, under `comptime`.
    Arms,
}

impl<'a> Parser<'a> {
    /// How deep the parser recurses into brackets, blocks and operators, and how tall a tree
    /// stands under its root, so whoever walks one recurses no deeper: more than written code
    /// has, and few enough frames for the stack, which a test holds it to. As clang's default
    /// `-fbracket-depth`
    /// ([`LangOptions.def`](https://github.com/llvm/llvm-project/blob/main/clang/include/clang/Basic/LangOptions.def)).
    /// Refused: growing the stack as rustc does, which takes unsafe code.
    pub(crate) const DEPTH_MAX: u16 = 256;

    pub(crate) fn new(ast: &'a mut Ast, text: &'a str) -> Self {
        let limit = Limit {
            at: ast.tokens().count() - 1,
            sure_end: u32::MAX,
        };
        Self {
            ast,
            text,
            pos: 0,
            depth: 0,
            heights: Vec::new(),
            scratch: Vec::new(),
            last_error: None,
            is_abandoned: false,
            // No token stands after one at the start.
            block_end: u32::MAX,
            unclosed: Unclosed::default(),
            limit,
            naming: Naming::Pattern,
            cut_at: None,
        }
    }

    pub(crate) fn file(mut self) {
        self.unclosed = Unclosed::find(&mut self);
        let docs = self.docs(T::ModuleDoc);
        let when = self.module_when();
        let mark = self.scratch.len();
        loop {
            self.item_run();
            if self.at(T::Eof) {
                break;
            }
            // A `}` that nothing opened.
            self.expected(Expected::Item);
            self.bump();
        }
        let items = self.list_finish(mark);
        self.finish_root(&Node::File { docs, when, items });
    }

    /// `@when(condition) module`, a line above every item: where the whole file is there.
    fn module_when(&mut self) -> Option<NodeId> {
        self.skip_newlines();
        if !self.at_when() {
            return None;
        }
        // To the `)` that closes the condition, on the one line.
        let mut end = 2;
        let mut depth = 0_u32;
        loop {
            match self.nth(end) {
                T::LParen => depth += 1,
                T::RParen if depth <= 1 => break,
                T::RParen => depth -= 1,
                T::Newline | T::Eof => return None,
                _ => {}
            }
            end += 1;
        }
        let is_module = self.nth(end + 1) == T::Ident
            && self.word(self.pos + end + 1) == "module"
            && matches!(self.nth(end + 2), T::Newline | T::Eof);
        is_module.then(|| {
            let when = self.when();
            self.bump();
            when
        })
    }

    pub(crate) fn manifest(mut self) {
        let mark = self.scratch.len();
        loop {
            self.skip_newlines();
            if self.at(T::Eof) {
                break;
            }
            let before = self.pos;
            if matches!(self.kind(), T::Doc | T::ModuleDoc) {
                self.expected(Expected::Key);
                self.bump();
                continue;
            }
            let entry = self.entry();
            self.scratch.push(entry);
            self.end_line();
            self.ensure_progress(before);
        }
        let entries = self.list_finish(mark);
        self.finish_root(&Node::Manifest { entries });
    }

    /// Items and statements mixed, as an example in `DESIGN.md` has them.
    #[cfg(test)]
    pub(crate) fn snippet(mut self) {
        let mark = self.scratch.len();
        loop {
            self.skip_newlines();
            if self.at(T::Eof) {
                break;
            }
            let before = self.pos;
            let node = if self.at_item() {
                self.item()
            } else {
                self.statement()
            };
            self.scratch.push(node);
            self.end_line();
            self.ensure_progress(before);
        }
        let items = self.list_finish(mark);
        self.finish_root(&Node::File {
            docs: NodeList::EMPTY,
            when: None,
            items,
        });
    }

    fn entry(&mut self) -> NodeId {
        let start = self.pos;
        if !self.kind().is_word() {
            self.expected(Expected::Key);
            return self.finish(start, Node::Error);
        }
        let key = self.bump();
        self.expect(T::Eq);
        let value = self.expression();
        self.finish(start, Node::Entry { key, value })
    }

    fn kind(&self) -> T {
        self.nth(0)
    }

    /// The kind of the token `n` after the next one, `Eof` past the end.
    fn nth(&self, n: u32) -> T {
        let at = self.pos + n;
        if at < self.limit.at {
            self.ast.tokens().kind_at(at)
        } else {
            T::Eof
        }
    }

    fn at(&self, kind: T) -> bool {
        self.kind() == kind
    }

    /// Takes the next token, unless it is `Eof`.
    fn bump(&mut self) -> TokenId {
        let id = Id::new(self.pos);
        if !self.at(T::Eof) {
            self.pos += 1;
        }
        id
    }

    fn eat(&mut self, kind: T) -> bool {
        let is_next = self.at(kind);
        if is_next {
            self.bump();
        }
        is_next
    }

    fn expect(&mut self, kind: T) -> bool {
        let is_next = self.eat(kind);
        if !is_next {
            self.expected(Expected::Token(kind));
        }
        is_next
    }

    fn name(&mut self) -> Option<TokenId> {
        if self.at(T::Ident) {
            Some(self.bump())
        } else {
            self.expected(Expected::Token(T::Ident));
            None
        }
    }

    fn skip_newlines(&mut self) {
        while self.eat(T::Newline) {}
    }

    /// The kind of the next token that is no line end and no documentation.
    fn after_docs(&self) -> T {
        let mut n = 0;
        while matches!(self.nth(n), T::Newline | T::Doc) {
            n += 1;
        }
        self.nth(n)
    }

    fn expected(&mut self, expected: Expected) {
        let found = self.kind();
        self.error(match found {
            T::Doc if expected != Expected::Key => SyntaxErrorKind::StrayDoc,
            _ => SyntaxErrorKind::Expected { expected, found },
        });
    }

    /// Reports `kind` at the next token.
    fn error(&mut self, kind: SyntaxErrorKind) {
        self.error_at(Id::new(self.pos), kind);
    }

    /// Reports `kind` at `token`, unless the lexer reported that token as no token.
    fn error_at(&mut self, token: TokenId, kind: SyntaxErrorKind) {
        let is_told =
            self.last_error == Some(token.index()) || token.index() >= self.limit.sure_end;
        if self.is_abandoned || is_told || self.ast.tokens().get(token).kind == T::Invalid {
            return;
        }
        self.last_error = Some(token.index());
        let at = self.ast.tokens().span(self.text, token);
        self.ast.push_error(SyntaxError { kind, at });
    }

    /// Adds a node that runs from the token `start` to the last one taken, or is `start` alone
    /// where none was. A node that would stand taller than the bound is an `Error` node, and
    /// the text is abandoned: a chain of operators nests the tree by its length, with no
    /// recursion here to count.
    fn finish(&mut self, start: u32, node: Node) -> NodeId {
        let last = if self.pos > start {
            self.pos - 1
        } else {
            start
        };
        let (ast, heights) = (&*self.ast, &self.heights);
        let mut below = 0;
        let mut see = |child: NodeId| below = below.max(heights[index::to_usize(child.index())]);
        node.fields(|_, shown| match shown {
            Shown::Node(Some(child)) => see(child),
            Shown::List(list) => ast.list(list).iter().copied().for_each(&mut see),
            Shown::Token(_) | Shown::Node(None) | Shown::Tag(_) => {}
        });
        let (node, below) = if below == Self::DEPTH_MAX {
            self.abandon();
            (Node::Error, 0)
        } else {
            (node, below)
        };
        self.heights.push(below + 1);
        self.ast.push(&node, Id::new(start), Id::new(last))
    }

    /// Adds the root over the items or entries built, which may stand as tall as the bound.
    fn finish_root(&mut self, root: &Node) {
        let last = self.pos.saturating_sub(1);
        self.ast.push(root, Id::new(0), Id::new(last));
    }

    /// Reports that the text nests past the bound, and stops reading it: what is built so far
    /// is closed at the end of the file, with nothing more reported.
    fn abandon(&mut self) {
        self.limit.sure_end = u32::MAX;
        self.error(SyntaxErrorKind::TooDeep);
        self.is_abandoned = true;
        self.pos = self.ast.tokens().count() - 1;
    }

    /// The first token of a node already built, where a node that wraps it starts.
    fn start_of(&self, node: NodeId) -> u32 {
        self.ast.token_range(node).0.index()
    }

    fn list_finish(&mut self, mark: usize) -> NodeList {
        let list = self.ast.push_list(&self.scratch[mark..]);
        self.scratch.truncate(mark);
        list
    }

    /// Runs `parse` one level deeper, or abandons the text where that passes the bound.
    fn nested(&mut self, parse: impl FnOnce(&mut Self) -> NodeId) -> NodeId {
        if self.depth == Self::DEPTH_MAX {
            self.abandon();
            return self.finish(self.pos, Node::Error);
        }
        self.depth += 1;
        let node = parse(self);
        self.depth -= 1;
        node
    }

    /// Skips to a token `stops` accepts, a line end, a closing bracket whose opener was not
    /// skipped, or `Eof`, and takes none of them. A bracketed group and a string are skipped
    /// whole.
    fn skip_until(&mut self, stops: impl Fn(T) -> bool) {
        let mut depth = 0_u32;
        loop {
            let kind = self.kind();
            match kind {
                // A substitution of a block is cut there.
                T::Eof | T::BlockLine | T::BlockEnd => break,
                _ if depth == 0 && (kind == T::Newline || stops(kind)) => break,
                T::StrStart | T::BlockStart => {
                    self.skip_string();
                    continue;
                }
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// Skips a string or a block, with the strings in its substitutions, or what there is of a
    /// string that its line's end cuts.
    fn skip_string(&mut self) {
        let is_block = self.at(T::BlockStart);
        let mut open = 0_u32;
        loop {
            match self.kind() {
                T::Newline | T::Eof => return,
                T::BlockLine | T::BlockEnd if !is_block => return,
                // What the line before it left open was cut there.
                T::BlockLine => open = 1,
                T::BlockEnd => open = 0,
                T::StrStart | T::BlockStart | T::SubstOpen => open += 1,
                T::StrEnd | T::SubstClose => open -= 1,
                _ => {}
            }
            self.bump();
            if open == 0 {
                return;
            }
        }
    }

    /// A statement, an item or a manifest's line ends at its line's end, before a `}` or at
    /// `Eof`. Anything else is reported and skipped, up to a keyword that starts nothing but a
    /// statement or an item, which is read as the next one.
    fn end_line(&mut self) {
        let is_cut = self.cut_at == Some(self.pos);
        if !is_cut && !matches!(self.kind(), T::Newline | T::RBrace | T::Eof) {
            self.expected(Expected::LineEnd);
            self.skip_until(|kind| {
                matches!(
                    kind,
                    T::KwLet
                        | T::KwDefer
                        | T::KwFn
                        | T::KwStruct
                        | T::KwEnum
                        | T::KwTrait
                        | T::KwEffect
                        | T::KwImpl
                        | T::KwUse
                        | T::KwPub
                        | T::KwExport
                        | T::KwExtern
                        | T::At
                )
            });
        }
    }

    /// Every loop of the parser takes a token a turn. Where a turn took none, as on a closing
    /// bracket nothing opened, this takes the one in the way, which has been reported.
    fn ensure_progress(&mut self, before: u32) {
        if self.pos == before {
            self.expected(Expected::LineEnd);
            self.bump();
        }
    }

    /// Adds items to the list being built, up to a `}` or `Eof`, which it does not take.
    fn item_run(&mut self) {
        while self.at_entry() {
            let before = self.pos;
            let item = self.item();
            self.scratch.push(item);
            self.end_line();
            self.ensure_progress(before);
        }
    }

    /// Whether an item, a field or a variant follows, on this line or below, and not the end of
    /// the braces around it. Documentation above that end is reported.
    fn at_entry(&mut self) -> bool {
        self.skip_newlines();
        if matches!(self.after_docs(), T::RBrace | T::Eof) {
            let docs = self.docs(T::Doc);
            self.stray_docs(docs);
        }
        !matches!(self.kind(), T::RBrace | T::Eof)
    }

    /// The lines of documentation here, each a token of `kind`.
    pub(super) fn docs(&mut self, kind: T) -> NodeList {
        let mark = self.scratch.len();
        while self.at(kind) {
            let start = self.pos;
            self.bump();
            let doc = self.finish(start, Node::Doc);
            self.scratch.push(doc);
        }
        self.list_finish(mark)
    }

    /// Reports `docs`, read where nothing below is documented, where there are any.
    pub(super) fn stray_docs(&mut self, docs: NodeList) {
        if let Some(&first) = self.ast.list(docs).first() {
            self.error_at(self.ast.token_range(first).0, SyntaxErrorKind::StrayDoc);
        }
    }

    /// The attributes before what is no item, and takes no condition.
    fn attributes(&mut self) -> NodeList {
        let (attributes, when) = self.item_attributes();
        if let Some(when) = when {
            self.error_at(self.ast.token_range(when).0, SyntaxErrorKind::WhenPlace);
        }
        attributes
    }

    /// The attributes before an item, and the `@when` among them.
    fn item_attributes(&mut self) -> (NodeList, Option<NodeId>) {
        let mark = self.scratch.len();
        let mut when = None;
        while self.at(T::At) {
            let start = self.pos;
            if self.at_when() {
                let marker = self.when();
                if when.is_some() {
                    self.error_at(Id::new(start), SyntaxErrorKind::WhenTwice);
                }
                when.get_or_insert(marker);
            } else {
                self.bump();
                let value = self.postfix();
                let attribute = self.finish(start, Node::Attribute { value });
                self.scratch.push(attribute);
            }
            self.skip_newlines();
        }
        (self.list_finish(mark), when)
    }

    fn at_when(&self) -> bool {
        self.at(T::At) && self.nth(1) == T::Ident && self.word(self.pos + 1) == "when"
    }

    /// `@when(condition)`.
    fn when(&mut self) -> NodeId {
        let start = self.pos;
        self.pos += 2;
        if !self.expect(T::LParen) {
            let condition = self.finish(start, Node::Error);
            return self.finish(start, Node::When { condition });
        }
        let condition = self.expression();
        self.expect(T::RParen);
        self.finish(start, Node::When { condition })
    }

    fn visibility(&mut self) -> Visibility {
        if self.eat(T::KwExport) {
            return Visibility::Exported;
        }
        if !self.eat(T::KwPub) {
            return Visibility::Private;
        }
        if !self.eat(T::LParen) {
            return Visibility::Package;
        }
        if !self.at_word("parent") {
            self.error(SyntaxErrorKind::PubOfOther);
        }
        if !matches!(self.kind(), T::RParen | T::Newline | T::Eof) {
            self.bump();
        }
        self.expect(T::RParen);
        Visibility::Parent
    }

    /// Whether an item starts here, and no statement.
    pub(super) fn at_item(&self) -> bool {
        match self.kind() {
            T::KwUnsafe if matches!(self.nth(1), T::KwImpl | T::KwTrait) => true,
            T::KwFn | T::KwAsync | T::KwUnsafe | T::KwExtern => self.at_function(),
            T::KwStruct
            | T::KwEnum
            | T::KwTrait
            | T::KwEffect
            | T::KwImpl
            | T::KwUse
            | T::KwPub
            | T::KwExport
            | T::At => true,
            _ => self.at_type_item() || self.at_test().is_some(),
        }
    }

    /// Which `test "name"` or `bench "name"` starts here: each is a word only there, as a module may
    /// have the name.
    fn at_test(&self) -> Option<TestKind> {
        if !self.at(T::Ident) || !matches!(self.nth(1), T::StrStart | T::BlockStart) {
            return None;
        }
        TestKind::of_word(self.word(self.pos))
    }

    /// Whether `type Name` starts here: `type` is a word only there, as a field may be named
    /// `f.type`.
    fn at_type_item(&self) -> bool {
        self.at_word("type") && self.nth(1) == T::Ident
    }

    /// Whether the name `word`, which is a word of the language in one place, is next.
    fn at_word(&self, word: &str) -> bool {
        self.at(T::Ident) && self.word(self.pos) == word
    }

    fn word(&self, token: u32) -> &str {
        self.ast.tokens().text(self.text, Id::new(token))
    }

    /// Whether a function starts here: `fn` before a name, under the words that stand before
    /// it, in whatever order. Elsewhere `fn` and `async fn` start a type, `async` a closure
    /// and `unsafe` a block. `extern`, which starts a variable of a library too, and `unsafe fn` start
    /// nothing else.
    fn at_function(&self) -> bool {
        let mut n = 0;
        let mut is_unsafe = false;
        // It ends at `Eof`, which is none of the words.
        loop {
            match self.nth(n) {
                // `pub(parent)`
                T::KwPub if self.nth(n + 1) == T::LParen => n += 3,
                T::KwAsync | T::KwPub | T::KwExport => {}
                T::KwUnsafe => is_unsafe = true,
                T::KwExtern => return true,
                _ => break,
            }
            n += 1;
        }
        self.nth(n) == T::KwFn && (is_unsafe || self.nth(n + 1) == T::Ident)
    }

    /// The words before a function's `fn`, after `visibility`, which is read as any item's.
    /// Each is taken wherever it stands, and reported where it follows one it stands before.
    fn words(&mut self, visibility: Visibility) -> Words {
        let mut words = Words {
            visibility,
            asyncness: Asyncness::Plain,
            safety: Safety::Safe,
            linkage: Linkage::Own,
            library: None,
        };
        if !self.at_function() {
            return words;
        }
        // The place of the word before in `pub async unsafe extern`, `pub` and `export` the first.
        let mut place_before = 0_u8;
        loop {
            let place = match self.kind() {
                T::KwPub | T::KwExport => 0,
                T::KwAsync => {
                    words.asyncness = Asyncness::Async;
                    1
                }
                T::KwUnsafe => {
                    words.safety = Safety::Unsafe;
                    2
                }
                T::KwExtern => {
                    words.linkage = Linkage::Extern;
                    3
                }
                _ => break,
            };
            if place <= place_before {
                self.error(SyntaxErrorKind::WordOrder);
            }
            place_before = place;
            if place == 0 {
                words.visibility = self.visibility();
            } else {
                self.bump();
            }
            if place == 3 && self.at(T::StrStart) {
                words.library = self.plain_text(SyntaxErrorKind::LibraryName);
            }
        }
        words
    }

    pub(super) fn item(&mut self) -> NodeId {
        self.nested(Self::item_unguarded)
    }

    fn item_unguarded(&mut self) -> NodeId {
        let docs = self.docs(T::Doc);
        let outer = self.limit;
        let Some(cut) = self.unclosed.cut_of(self.pos) else {
            // What is wrong with an item inside another is its own.
            self.limit.sure_end = outer.sure_end.max(outer.at);
            let item = self.item_after(docs);
            self.limit = outer;
            return item;
        };
        for brace in self.unclosed.braces_of(self.pos) {
            let at = self.ast.tokens().span(self.text, Id::new(brace));
            let kind = SyntaxErrorKind::Unclosed;
            self.ast.push_error(SyntaxError { kind, at });
        }
        self.limit = Limit {
            at: cut.end.min(outer.at),
            sure_end: cut.brace + 1,
        };
        let item = self.item_after(docs);
        self.limit = outer;
        self.pos = self.pos.max(cut.end);
        self.cut_at = Some(self.pos);
        item
    }

    /// An item, its documentation read.
    fn item_after(&mut self, docs: NodeList) -> NodeId {
        let start = self.pos;
        let (attributes, when) = self.item_attributes();
        let marks = Marks {
            docs,
            attributes,
            when,
        };
        let visibility = self.visibility();
        let before_words = self.pos;
        let words = self.words(visibility);
        let has_words = self.pos > before_words;
        // `unsafe impl`: the mark is the block's or the trait's, where a function's is one of its
        // words.
        let safety = if self.at(T::KwUnsafe) && matches!(self.nth(1), T::KwImpl | T::KwTrait) {
            self.bump();
            Safety::Unsafe
        } else {
            Safety::Safe
        };
        let kind = self.kind();
        if matches!(kind, T::KwLet | T::KwMut)
            && words.linkage == Linkage::Extern
            && words.asyncness == Asyncness::Plain
        {
            return self.extern_let(start, marks, words);
        }
        // An item that takes no attribute, and one that takes no `pub` or `export` either.
        let unmarkable = match kind {
            T::KwImpl => visibility != Visibility::Private,
            T::KwUse | T::KwLet | T::KwMut => !has_words && self.pos > start,
            _ if self.at_type_item() || self.at_test().is_some() => {
                visibility != Visibility::Private
            }
            _ => false,
        };
        if unmarkable {
            self.error(SyntaxErrorKind::Unmarkable);
        } else if let Some(when) = when
            && self.at_type_item()
        {
            self.error_at(self.ast.token_range(when).0, SyntaxErrorKind::WhenPlace);
        }
        if !has_words && matches!(kind, T::KwUse | T::KwLet | T::KwMut) {
            self.stray_docs(docs);
        }
        match kind {
            T::KwFn => self.function(start, marks, words),
            // After `extern`, which starts a function or a variable alone.
            _ if has_words => {
                self.expected(Expected::Token(T::KwFn));
                self.error_line(start)
            }
            T::KwStruct | T::KwEnum | T::KwTrait | T::KwEffect => {
                self.type_item(start, marks, visibility, safety)
            }
            T::KwImpl => self.implementation(start, marks, safety),
            _ if let Some(kind) = self.at_test() => self.test(kind, start, marks),
            _ if self.at_type_item() => {
                self.bump();
                let Some(name) = self.name() else {
                    return self.error_line(start);
                };
                let bounds = self.eat(T::Colon).then(|| self.ty());
                let ty = self.eat(T::Eq).then(|| self.ty());
                self.finish(
                    start,
                    Node::AssocType {
                        docs,
                        attributes: marks.attributes,
                        name,
                        bounds,
                        ty,
                    },
                )
            }
            T::KwUse => {
                self.bump();
                self.use_path(start)
            }
            T::KwComptime if !matches!(self.nth(1), T::KwIf | T::KwFor | T::KwMatch) => {
                self.comptime_let(start, marks, visibility)
            }
            T::KwLet | T::KwMut => self.statement(),
            _ => {
                self.expected(Expected::Item);
                self.error_line(start)
            }
        }
    }

    /// Takes `let` or `mut`, the next token.
    fn binding_word(&mut self) -> Mutability {
        let word = if self.at(T::KwMut) {
            Mutability::Mutable
        } else {
            Mutability::Shared
        };
        self.bump();
        word
    }

    /// `let name: T` or `mut name: T`, a variable of a library, after its `words`.
    fn extern_let(&mut self, start: u32, marks: Marks, words: Words) -> NodeId {
        let mutability = self.binding_word();
        let Some(name) = self.name() else {
            return self.error_line(start);
        };
        self.expect(T::Colon);
        let ty = self.ty();
        self.finish(
            start,
            Node::ExternLet {
                docs: marks.docs,
                attributes: marks.attributes,
                when: marks.when,
                visibility: words.visibility,
                safety: words.safety,
                library: words.library,
                mutability,
                name,
                ty,
            },
        )
    }

    /// What follows `use`: names with dots between them, the last of which may be several in braces.
    fn use_path(&mut self, start: u32) -> NodeId {
        let Some(name) = self.name() else {
            return self.error_line(start);
        };
        let mut path = self.finish(name.index(), Node::Name);
        let mut names = NodeList::EMPTY;
        while self.eat(T::Dot) {
            if self.at(T::LBrace) {
                if self.nth(1) == T::RBrace {
                    self.bump();
                    self.expected(Expected::Token(T::Ident));
                    self.bump();
                } else {
                    let open = Id::new(self.pos);
                    let error_count = self.ast.errors().len();
                    names = self.brace_list(Self::bare_name);
                    if names.len() == 1 && self.ast.errors().len() == error_count {
                        self.error_at(open, SyntaxErrorKind::OneInBraces);
                    }
                }
                break;
            }
            let Some(field) = self.name() else {
                break;
            };
            path = self.finish(
                name.index(),
                Node::Field {
                    base: path,
                    name: field,
                },
            );
        }
        self.finish(start, Node::Use { path, names })
    }

    fn bare_name(&mut self) -> NodeId {
        let start = self.pos;
        let node = self.name().map_or(Node::Error, |_| Node::Name);
        self.finish(start, node)
    }

    /// An `Error` node for an item or a statement that cannot be read: the rest of its line.
    fn error_line(&mut self, start: u32) -> NodeId {
        self.skip_until(|_| false);
        self.finish(start, Node::Error)
    }

    fn function(&mut self, start: u32, marks: Marks, words: Words) -> NodeId {
        self.bump();
        let Some(name) = self.name() else {
            return self.error_line(start);
        };
        let generics = self.generics();
        let mut variadic = None;
        let params = if self.expect(T::LParen) {
            self.comma_list_with(T::RParen, |parser| {
                if !parser.at(T::DotDotDot) {
                    return Some(parser.param());
                }
                let is_last = match parser.nth(1) {
                    T::RParen => true,
                    T::Comma => parser.nth(2) == T::RParen,
                    _ => false,
                };
                if is_last {
                    variadic = Some(Id::new(parser.pos));
                } else {
                    parser.error(SyntaxErrorKind::VariadicNotLast);
                }
                parser.bump();
                None
            })
        } else {
            NodeList::EMPTY
        };
        let ret = self.eat(T::Arrow).then(|| self.ty());
        self.refuse_unit(ret);
        let from = self.from(ret);
        let uses = self.uses(UsesOf::Function);
        let body = self.at(T::LBrace).then(|| self.block());
        let function = Node::Fn {
            docs: marks.docs,
            attributes: marks.attributes,
            when: marks.when,
            visibility: words.visibility,
            asyncness: words.asyncness,
            safety: words.safety,
            linkage: words.linkage,
            library: words.library,
            name,
            generics,
            params,
            variadic,
            ret,
            from,
            uses,
            body,
        };
        self.finish(start, function)
    }

    fn test(&mut self, kind: TestKind, start: u32, marks: Marks) -> NodeId {
        self.bump();
        let start_of_name = Id::new(self.pos);
        let name = self.plain_text(SyntaxErrorKind::TestName(kind));
        let name = name.unwrap_or(start_of_name);
        let mut asyncness = Asyncness::Plain;
        let mut params = NodeList::EMPTY;
        let mut ret = None;
        let uses = if matches!(self.kind(), T::KwFn | T::KwAsync) {
            if self.eat(T::KwAsync) {
                asyncness = Asyncness::Async;
            }
            self.expect(T::KwFn);
            if self.expect(T::LParen) {
                params = self.comma_list(T::RParen, Self::param);
            }
            ret = self.eat(T::Arrow).then(|| self.ty());
            self.uses(UsesOf::Function)
        } else {
            NodeList::EMPTY
        };
        if !self.at(T::LBrace) {
            self.expected(Expected::Token(T::LBrace));
            return self.error_line(start);
        }
        let body = self.block();
        let test = Node::Test {
            kind,
            docs: marks.docs,
            attributes: marks.attributes,
            when: marks.when,
            asyncness,
            name,
            params,
            ret,
            uses,
            body,
        };
        self.finish(start, test)
    }

    /// The text of the string here, which is plain, or `wrong`.
    fn plain_text(&mut self, wrong: SyntaxErrorKind) -> Option<TokenId> {
        if self.nth(1) == T::StrText && self.nth(2) == T::StrEnd && self.is_plain(self.pos + 1) {
            self.pos += 3;
            return Some(Id::new(self.pos - 2));
        }
        self.error(wrong);
        self.string();
        None
    }

    /// Whether the token `token` of a string's text is printed as it is written, on one line.
    fn is_plain(&self, token: u32) -> bool {
        let text = self.ast.tokens().text(self.text, Id::new(token));
        !text.contains(|c: char| c == '\\' || c.is_control())
    }

    fn param(&mut self) -> NodeId {
        let start = self.pos;
        let mutability = if self.eat(T::KwMut) {
            Mutability::Mutable
        } else {
            Mutability::Shared
        };
        let Some(name) = self.name() else {
            return self.finish(start, Node::Error);
        };
        self.expect(T::Colon);
        let ty = self.ty();
        self.finish(
            start,
            Node::Param {
                mutability,
                name,
                ty,
            },
        )
    }

    /// Reports the opening bracket here by `kind` where `close` is right after it.
    fn refuse_empty(&mut self, close: T, kind: SyntaxErrorKind) {
        if self.nth(1) == close {
            self.error(kind);
        }
    }

    /// Reports the result `ret` of a function where it is `()`, which is what no result is.
    pub(super) fn refuse_unit(&mut self, ret: Option<NodeId>) {
        if let Some(ret) = ret
            && self.ast.node(ret) == Node::Unit
        {
            self.error_at(Id::new(self.start_of(ret)), SyntaxErrorKind::UnitResult);
        }
    }

    /// The comma right before the `)` that was read, if there is one.
    fn last_comma(&self) -> Option<TokenId> {
        let [comma, close] = [2, 1].map(|back| Id::new(self.pos - back));
        let tokens = self.ast.tokens();
        (tokens.get(close).kind == T::RParen && tokens.get(comma).kind == T::Comma).then_some(comma)
    }

    /// `[T, A: Bound = Heap, @must_close U, comptime N: usize]`, or nothing.
    fn generics(&mut self) -> NodeList {
        if self.at(T::LBracket) {
            self.refuse_empty(T::RBracket, SyntaxErrorKind::EmptyBrackets);
            self.bump();
            self.comma_list(T::RBracket, Self::generic_param)
        } else {
            NodeList::EMPTY
        }
    }

    fn generic_param(&mut self) -> NodeId {
        let start = self.pos;
        let attributes = self.attributes();
        // A value parameter takes no marker.
        if !attributes.is_empty() && self.at(T::KwComptime) {
            self.error(SyntaxErrorKind::Unmarkable);
        }
        let is_value = self.eat(T::KwComptime);
        let Some(name) = self.name() else {
            return self.finish(start, Node::Error);
        };
        let node = if is_value {
            self.expect(T::Colon);
            let ty = self.ty();
            Node::ValueParam { name, ty }
        } else {
            let bound = self.eat(T::Colon).then(|| self.ty());
            let default = self.eat(T::Eq).then(|| self.ty());
            Node::TypeParam {
                attributes,
                name,
                bound,
                default,
            }
        };
        self.finish(start, node)
    }

    /// `from map` or `from (a, b)` after the type `ret` of a result, or nothing. `from` is a name
    /// anywhere else.
    pub(super) fn from(&mut self, ret: Option<NodeId>) -> NodeList {
        if ret.is_none() || !self.at_word("from") {
            return NodeList::EMPTY;
        }
        self.bump();
        let start = self.pos;
        if !self.eat(T::LParen) {
            let mark = self.scratch.len();
            let name = self.borrowed_name();
            self.scratch.push(name);
            return self.list_finish(mark);
        }
        let names = self.comma_list(T::RParen, Self::borrowed_name);
        if names.len() < 2 {
            self.error_at(Id::new(start), SyntaxErrorKind::FromInParens);
        }
        names
    }

    /// `map`, `inner(self)` or `static`, one of what `from` names. `inner` is a name anywhere else.
    fn borrowed_name(&mut self) -> NodeId {
        if self.at(T::KwStatic) {
            let start = self.pos;
            self.bump();
            return self.finish(start, Node::Static);
        }
        if !self.at_word("inner") || self.nth(1) != T::LParen {
            return self.bare_name();
        }
        let start = self.pos;
        self.bump();
        self.bump();
        let param = self.bare_name();
        self.expect(T::RParen);
        self.finish(start, Node::Inner { param })
    }

    /// `uses Fs, dyn Net`, or nothing.
    pub(super) fn uses(&mut self, of: UsesOf) -> NodeList {
        if !self.eat(T::KwUses) {
            return NodeList::EMPTY;
        }
        let mark = self.scratch.len();
        loop {
            let effect = self.used_effect();
            self.scratch.push(effect);
            let goes_on = self.at(T::Comma)
                && match of {
                    UsesOf::Function => true,
                    UsesOf::FnType => self.nth(1) == T::KwDyn,
                };
            if !goes_on {
                break;
            }
            self.bump();
        }
        self.list_finish(mark)
    }

    /// `+ Send + Sync`, or nothing: the names that end a `fn` type and a `dyn Trait`. A `+`
    /// there is the type's and no operator's.
    pub(super) fn marks(&mut self) -> NodeList {
        let mark = self.scratch.len();
        while self.eat(T::Plus) {
            let start = self.pos;
            if self.name().is_none() {
                break;
            }
            let name = self.finish(start, Node::Name);
            self.scratch.push(name);
        }
        self.list_finish(mark)
    }

    /// An effect of a `uses` list: `dyn` or nothing, then its path.
    fn used_effect(&mut self) -> NodeId {
        let start = self.pos;
        let form = if self.eat(T::KwDyn) {
            EffectForm::Dyn
        } else {
            EffectForm::Plain
        };
        if self.at(T::KwImpl) {
            self.error(SyntaxErrorKind::ImplOfEffect);
            self.bump();
        }
        let effect = self.nested(Self::postfix);
        self.finish(start, Node::UsedEffect { form, effect })
    }

    /// A struct, an enum, a trait, of `safety`, or an effect, which has no generics: a name, generics,
    /// and members in braces.
    fn type_item(
        &mut self,
        start: u32,
        marks: Marks,
        visibility: Visibility,
        safety: Safety,
    ) -> NodeId {
        let keyword = self.kind();
        self.bump();
        let Some(name) = self.name() else {
            return self.error_line(start);
        };
        if keyword == T::KwEffect && self.at(T::LBracket) {
            self.error(SyntaxErrorKind::GenericEffect);
        }
        let generics = self.generics();
        let node = match keyword {
            T::KwStruct => Node::Struct {
                docs: marks.docs,
                attributes: marks.attributes,
                when: marks.when,
                visibility,
                name,
                generics,
                members: self.brace_list(Self::member),
            },
            T::KwEnum => Node::Enum {
                docs: marks.docs,
                attributes: marks.attributes,
                when: marks.when,
                visibility,
                name,
                generics,
                variants: self.brace_list(Self::variant),
            },
            T::KwTrait => Node::Trait {
                docs: marks.docs,
                attributes: marks.attributes,
                when: marks.when,
                visibility,
                safety,
                name,
                generics,
                bounds: self.eat(T::Colon).then(|| self.ty()),
                items: self.item_body(),
            },
            T::KwEffect => Node::Effect {
                docs: marks.docs,
                attributes: marks.attributes,
                when: marks.when,
                visibility,
                name,
                items: self.item_body(),
            },
            _ => unreachable!("the caller saw one of the four keywords"),
        };
        self.finish(start, node)
    }

    fn item_body(&mut self) -> NodeList {
        if !self.expect(T::LBrace) {
            return NodeList::EMPTY;
        }
        let mark = self.scratch.len();
        self.item_run();
        self.expect(T::RBrace);
        self.list_finish(mark)
    }

    fn implementation(&mut self, start: u32, marks: Marks, safety: Safety) -> NodeId {
        self.bump();
        // A `[` here is always the block's generics, so a slice type is implemented as
        // `impl[T] [T]`.
        let generics = self.generics();
        let first = self.ty();
        let (implemented, ty) = if self.eat(T::KwFor) {
            (Some(first), self.ty())
        } else {
            (None, first)
        };
        let items = self.item_body();
        let node = Node::Impl {
            docs: marks.docs,
            attributes: marks.attributes,
            when: marks.when,
            safety,
            generics,
            implemented,
            ty,
            items,
        };
        self.finish(start, node)
    }

    /// A field of a struct or of a variant, or a `comptime if` or `comptime for` over them.
    fn member(&mut self) -> NodeId {
        let docs = self.docs(T::Doc);
        let start = self.pos;
        if self.at(T::KwComptime) {
            self.stray_docs(docs);
            return self.comptime(Body::Members);
        }
        let attributes = self.attributes();
        let visibility = self.visibility();
        let name = self.postfix();
        self.expect(T::Colon);
        let ty = self.ty();
        let default = self.eat(T::Eq).then(|| self.expression());
        self.finish(
            start,
            Node::FieldDecl {
                docs,
                attributes,
                visibility,
                name,
                ty,
                default,
            },
        )
    }

    pub(super) fn members_block(&mut self) -> NodeId {
        self.nested(|parser| {
            let start = parser.pos;
            let members = parser.brace_list(Self::member);
            parser.finish(start, Node::Members { members })
        })
    }

    /// A field in the braces of a `comptime` block in a value of a struct or a variant.
    fn field_value(&mut self) -> NodeId {
        let start = self.pos;
        if self.at(T::KwComptime) {
            return self.comptime(Body::Fields);
        }
        let name = self.postfix();
        let is_short = self.ast.node(name) == Node::Name
            && self.at(T::Colon)
            && matches!(self.nth(1), T::Comma | T::RBrace | T::Newline);
        let value = if is_short {
            let value = self.finish(start, Node::Name);
            self.bump();
            value
        } else {
            self.expect(T::Colon);
            self.expression()
        };
        self.finish(start, Node::FieldValue { name, value })
    }

    pub(super) fn fields_block(&mut self) -> NodeId {
        self.nested(|parser| {
            let start = parser.pos;
            let fields = parser.brace_list(Self::field_value);
            parser.finish(start, Node::Fields { fields })
        })
    }

    fn variant(&mut self) -> NodeId {
        let docs = self.docs(T::Doc);
        let start = self.pos;
        let attributes = self.attributes();
        let Some(name) = self.name() else {
            return self.finish(start, Node::Error);
        };
        let fields = if self.at(T::LParen) {
            self.refuse_empty(T::RParen, SyntaxErrorKind::EmptyFields);
            self.bump();
            self.comma_list(T::RParen, Self::member)
        } else if self.at(T::LBrace) {
            self.error(SyntaxErrorKind::VariantInBraces);
            self.brace_list(Self::member)
        } else {
            NodeList::EMPTY
        };
        self.finish(
            start,
            Node::Variant {
                docs,
                attributes,
                name,
                fields,
            },
        )
    }

    /// `comptime name: ty = value`, at the `comptime`.
    pub(super) fn comptime_let(
        &mut self,
        start: u32,
        marks: Marks,
        visibility: Visibility,
    ) -> NodeId {
        self.bump();
        let Some(name) = self.name() else {
            return self.error_line(start);
        };
        let ty = self.eat(T::Colon).then(|| self.ty());
        self.expect(T::Eq);
        let value_start = self.pos;
        let mut value = self.expression();
        // The braces tell a function from the type of one.
        if self.at(T::LBrace) && matches!(self.ast.node(value), Node::FnType { .. }) {
            let signature = value;
            let body = self.block();
            value = self.finish(value_start, Node::ComptimeFn { signature, body });
        }
        self.finish(
            start,
            Node::ComptimeLet {
                docs: marks.docs,
                attributes: marks.attributes,
                when: marks.when,
                visibility,
                name,
                ty,
                value,
            },
        )
    }

    /// After the opening bracket: items between commas up to `close`, which it takes. A line
    /// end closes the list too, reported: a missing bracket does not take the lines below.
    pub(super) fn comma_list(&mut self, close: T, item: fn(&mut Self) -> NodeId) -> NodeList {
        self.comma_list_with(close, |parser| Some(item(parser)))
    }

    /// As [`comma_list`](Self::comma_list), of items each of which may stand for no node.
    fn comma_list_with(
        &mut self,
        close: T,
        mut item: impl FnMut(&mut Self) -> Option<NodeId>,
    ) -> NodeList {
        let mark = self.scratch.len();
        while !self.at(close) && !self.at(T::Eof) {
            if let Some(node) = item(self) {
                self.scratch.push(node);
            }
            if self.eat(T::Comma) {
                continue;
            }
            if self.ends_in_comptime(mark) {
                self.skip_newlines();
                continue;
            }
            if !self.at(close) {
                self.expected(Expected::CommaOr(close));
                // Not into a `{`: where the closing bracket is missing, the block after the
                // list is read as one.
                self.skip_until(|kind| kind == T::Comma || kind == close || kind == T::LBrace);
                if self.eat(T::Comma) {
                    continue;
                }
            }
            break;
        }
        self.expect(close);
        self.list_finish(mark)
    }

    /// Whether the last of the list that starts at `mark` is a `comptime` block of more of it,
    /// which needs no comma after it.
    fn ends_in_comptime(&self, mark: usize) -> bool {
        self.scratch[mark..]
            .last()
            .is_some_and(|&node| match self.ast.node(node) {
                Node::Comptime { inner } => match self.ast.node(inner) {
                    Node::If { then: body, .. } | Node::For { body, .. } => {
                        matches!(
                            self.ast.node(body),
                            Node::Members { .. } | Node::Fields { .. } | Node::Arms { .. }
                        )
                    }
                    _ => false,
                },
                _ => false,
            })
    }

    /// Items between commas in braces, each on lines of its own or not. A `comptime` block
    /// among them needs no comma after it.
    pub(super) fn brace_list(&mut self, item: fn(&mut Self) -> NodeId) -> NodeList {
        if !self.expect(T::LBrace) {
            return NodeList::EMPTY;
        }
        let mark = self.scratch.len();
        while self.at_entry() {
            let before = self.pos;
            let node = item(self);
            self.scratch.push(node);
            let is_block = self.ends_in_comptime(mark);
            let is_last = matches!(self.after_docs(), T::RBrace | T::Eof);
            if !self.eat(T::Comma) && !is_block && !is_last {
                // Reported where the comma is missing. At a line's end nothing is skipped, so
                // the item on the next line is read.
                if self.at(T::FatArrow) && matches!(self.ast.node(node), Node::Arm { .. }) {
                    self.error(SyntaxErrorKind::ArmGoesOn);
                } else {
                    self.expected(Expected::CommaOr(T::RBrace));
                }
                self.skip_until(|kind| kind == T::Comma);
                self.eat(T::Comma);
            }
            self.ensure_progress(before);
        }
        self.expect(T::RBrace);
        self.list_finish(mark)
    }
}

#[cfg(test)]
mod tests;
