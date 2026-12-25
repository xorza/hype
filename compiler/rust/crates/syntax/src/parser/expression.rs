use core::mem;

use collections::Id;

use crate::error::{Expected, SyntaxErrorKind};
use crate::node::{
    Asyncness, BinaryOp, Capture, Mutability, Node, NodeId, NodeList, RangeLimits, UnaryOp,
    Visibility,
};
use crate::parser::{Body, Marks, Naming, Parser, UsesOf};
use crate::token::{TokenId, TokenKind as T};

/// How tightly an operator holds its operands: Rust's order, with `else` and `catch` between
/// assignment and the ranges.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Power {
    Assignment,
    Else,
    Range,
    Or,
    And,
    Comparison,
    BitOr,
    BitXor,
    BitAnd,
    Shift,
    Sum,
    Product,
    /// Above every operator: only a prefix or a postfix expression.
    Prefix,
}

impl Power {
    /// The next tighter one: what the right side of a left-associative operator is read at.
    const fn tighter(self) -> Self {
        match self {
            Self::Assignment => Self::Else,
            Self::Else => Self::Range,
            Self::Range => Self::Or,
            Self::Or => Self::And,
            Self::And => Self::Comparison,
            Self::Comparison => Self::BitOr,
            Self::BitOr => Self::BitXor,
            Self::BitXor => Self::BitAnd,
            Self::BitAnd => Self::Shift,
            Self::Shift => Self::Sum,
            Self::Sum => Self::Product,
            Self::Product | Self::Prefix => Self::Prefix,
        }
    }

    const fn of(kind: T) -> Option<(BinaryOp, Self)> {
        use BinaryOp as B;
        Some(match kind {
            T::Star => (B::Mul, Self::Product),
            T::Slash => (B::Div, Self::Product),
            T::Percent => (B::Rem, Self::Product),
            T::Plus => (B::Add, Self::Sum),
            T::Minus => (B::Sub, Self::Sum),
            T::Shl => (B::Shl, Self::Shift),
            T::Shr => (B::Shr, Self::Shift),
            T::Amp => (B::BitAnd, Self::BitAnd),
            T::Caret => (B::BitXor, Self::BitXor),
            T::Pipe => (B::BitOr, Self::BitOr),
            T::EqEq => (B::Eq, Self::Comparison),
            T::BangEq => (B::Ne, Self::Comparison),
            T::Lt => (B::Lt, Self::Comparison),
            T::LtEq => (B::Le, Self::Comparison),
            T::Gt => (B::Gt, Self::Comparison),
            T::GtEq => (B::Ge, Self::Comparison),
            T::AmpAmp => (B::And, Self::And),
            T::PipePipe => (B::Or, Self::Or),
            T::Eq => (B::Assign, Self::Assignment),
            T::PlusEq => (B::AddAssign, Self::Assignment),
            T::MinusEq => (B::SubAssign, Self::Assignment),
            T::StarEq => (B::MulAssign, Self::Assignment),
            T::SlashEq => (B::DivAssign, Self::Assignment),
            T::PercentEq => (B::RemAssign, Self::Assignment),
            T::AmpEq => (B::BitAndAssign, Self::Assignment),
            T::PipeEq => (B::BitOrAssign, Self::Assignment),
            T::CaretEq => (B::BitXorAssign, Self::Assignment),
            T::ShlEq => (B::ShlAssign, Self::Assignment),
            T::ShrEq => (B::ShrAssign, Self::Assignment),
            _ => return None,
        })
    }
}

impl Parser<'_> {
    pub(super) fn statement(&mut self) -> NodeId {
        let start = self.pos;
        match self.kind() {
            // Read whole, so the one mistake is one error and the body goes on after it.
            _ if self.at_item() => {
                self.error(SyntaxErrorKind::ItemInBody);
                self.item()
            }
            T::KwLet | T::KwMut => {
                let mut word_at = start;
                let mut word = self.binding_word();
                if word == Mutability::Shared && self.at(T::KwMut) {
                    self.error(SyntaxErrorKind::LetMut);
                    word_at = self.pos;
                    word = self.binding_word();
                }
                let Some(pattern) = self.covered(word_at, word, Self::pattern) else {
                    return self.error_line(start);
                };
                self.binding(start, pattern)
            }
            _ if self.at_worded_pattern() => {
                let pattern = self.naming_by(Naming::Each, Self::pattern);
                self.binding(start, pattern)
            }
            T::KwComptime if !matches!(self.nth(1), T::KwIf | T::KwFor | T::KwMatch) => {
                let marks = Marks {
                    docs: NodeList::EMPTY,
                    attributes: NodeList::EMPTY,
                    when: None,
                };
                self.comptime_let(start, marks, Visibility::Private)
            }
            T::KwDefer => {
                self.bump();
                let value = self.action();
                self.finish(start, Node::Defer { value })
            }
            _ => self.action(),
        }
    }

    /// What stands after `word`, which is at `word_at`: a name, or a pattern each name of which it
    /// is the word of, read by `read`.
    fn covered(
        &mut self,
        word_at: u32,
        word: Mutability,
        read: fn(&mut Self) -> NodeId,
    ) -> Option<NodeId> {
        let has_brackets = match self.kind() {
            T::LParen | T::Dot => true,
            T::Ident => matches!(self.nth(1), T::LParen | T::LBracket | T::Dot),
            _ => false,
        };
        if word == Mutability::Mutable && !has_brackets {
            let name = self.name()?;
            return Some(self.finish(word_at, Node::MutBind { name }));
        }
        Some(self.naming_by(Naming::Covered(word), read))
    }

    fn naming_by<T>(&mut self, naming: Naming, read: impl FnOnce(&mut Self) -> T) -> T {
        let around = mem::replace(&mut self.naming, naming);
        let read = read(self);
        self.naming = around;
        read
    }

    /// Whether a pattern before its `=` is next, whose names have a word each: a `let` or a `mut`
    /// in the brackets tells it from a call.
    fn at_worded_pattern(&self) -> bool {
        if !matches!(self.kind(), T::Ident | T::LParen) {
            return false;
        }
        let mut depth = 0_u32;
        let mut has_word = false;
        let mut before = T::Newline;
        for n in 0.. {
            let kind = self.nth(n);
            match kind {
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket if depth > 0 => depth -= 1,
                T::Eq | T::Colon if depth == 0 => return has_word,
                T::Ident | T::Dot | T::Pipe => {}
                // No pattern has a block, so each token is passed once.
                T::LBrace | T::RBrace | T::Eof => return false,
                _ if depth == 0 => return false,
                T::KwLet => has_word = true,
                T::KwMut if !matches!(before, T::Amp | T::AmpAmp | T::Star) => has_word = true,
                _ => {}
            }
            before = kind;
        }
        unreachable!("the tokens end with `Eof`");
    }

    /// Whether a name that a pattern of a statement binds is next, and no type or variant: of those
    /// `None` alone stands with nothing around it.
    fn at_new_name(&self) -> bool {
        self.naming != Naming::Pattern
            && self.at(T::Ident)
            && matches!(self.nth(1), T::Comma | T::RParen | T::Pipe)
            && self.word(self.pos) != "None"
    }

    /// The name at `name`, just read, which has no word of its own.
    fn new_name(&mut self, name: TokenId) -> NodeId {
        let node = match self.naming {
            Naming::Covered(Mutability::Mutable) => Node::MutBind { name },
            Naming::Covered(Mutability::Shared) | Naming::Pattern => Node::Name,
            Naming::Each => {
                self.error_at(name, SyntaxErrorKind::NameWithoutWord);
                Node::Name
            }
        };
        self.finish(name.index(), node)
    }

    /// Whether the word of a name is next: a `let` is one in a statement alone.
    fn at_own_word(&self) -> bool {
        self.at(T::KwMut) || self.at(T::KwLet) && self.naming != Naming::Pattern
    }

    /// Takes the word of a name, or of the brackets after it.
    fn own_word(&mut self) -> Mutability {
        if matches!(self.naming, Naming::Covered(_)) {
            self.error(SyntaxErrorKind::SecondWord);
        }
        self.binding_word()
    }

    /// `: ty = value`, after the pattern of a statement.
    fn binding(&mut self, start: u32, pattern: NodeId) -> NodeId {
        let ty = self.eat(T::Colon).then(|| self.ty());
        self.expect(T::Eq);
        let value = self.expression();
        self.finish(start, Node::Let { pattern, ty, value })
    }

    pub(super) fn expression(&mut self) -> NodeId {
        let value = self.binary(Power::Else);
        self.refuse_assignment(value)
    }

    /// An assignment, or an expression: a statement, or what an arm or a closure does.
    fn action(&mut self) -> NodeId {
        let place = self.binary(Power::Else);
        let Some(op) = self.assignment() else {
            return place;
        };
        let assigned = self.assigned(place, op);
        self.refuse_assignment(assigned)
    }

    fn assignment(&self) -> Option<BinaryOp> {
        let (op, power) = Power::of(self.kind())?;
        (power == Power::Assignment).then_some(op)
    }

    /// `place = value`, from its operator on.
    fn assigned(&mut self, place: NodeId, op: BinaryOp) -> NodeId {
        let start = self.start_of(place);
        self.bump();
        let rhs = self.binary(Power::Else);
        self.finish(
            start,
            Node::Binary {
                op,
                lhs: place,
                rhs,
            },
        )
    }

    /// Reports each assignment to `value`, which stands where a value is taken, and reads it.
    fn refuse_assignment(&mut self, mut value: NodeId) -> NodeId {
        while let Some(op) = self.assignment() {
            self.error(SyntaxErrorKind::AssignmentAsValue);
            value = self.assigned(value, op);
        }
        value
    }

    /// A type is written in the grammar of expressions. It stops before `=` and `else`.
    pub(super) fn ty(&mut self) -> NodeId {
        let ty = self.binary(Power::Range);
        self.refuse_parens(ty);
        ty
    }

    /// Reports parentheses around the whole of `node`, which ends where what it stands in goes on.
    /// A block before the block of a head is easier to read in them.
    fn refuse_parens(&mut self, node: NodeId) {
        if let Node::Paren { inner } = self.ast.node(node)
            && !matches!(
                self.ast.node(inner),
                Node::Else { .. } | Node::Catch { .. } | Node::Paren { .. }
            )
            && !self.is_block(inner)
            && self.last_comma().is_none()
        {
            let start = Id::new(self.start_of(node));
            self.error_at(start, SyntaxErrorKind::NeedlessParens);
        }
    }

    /// Whether `node` is an expression that ends with a block, after which nothing goes on.
    fn is_block(&self, node: NodeId) -> bool {
        matches!(
            self.ast.node(node),
            Node::If { .. }
                | Node::Match { .. }
                | Node::For { .. }
                | Node::While { .. }
                | Node::Loop { .. }
                | Node::With { .. }
                | Node::Block { .. }
                | Node::Comptime { .. }
        )
    }

    /// Reports an operator, or what follows a value with no space, right after a block that is one.
    fn refuse_after_block(&mut self) {
        if self.block_end == self.pos {
            self.error(SyntaxErrorKind::AfterBlock);
        }
    }

    /// The expression in the head of a construct, before its `{` or its `=`: it holds no
    /// assignment and no `else`.
    fn head(&mut self) -> NodeId {
        let head = self.binary(Power::Range);
        self.refuse_parens(head);
        head
    }

    /// A pattern is written in the grammar of expressions, `A | B` its loosest form.
    fn pattern(&mut self) -> NodeId {
        let pattern = self.binary(Power::BitOr);
        self.refuse_parens(pattern);
        pattern
    }

    /// An expression whose operators all hold at least as tightly as `min`.
    fn binary(&mut self, min: Power) -> NodeId {
        self.nested(|parser| parser.binary_unguarded(min))
    }

    fn binary_unguarded(&mut self, min: Power) -> NodeId {
        let mut lhs = self.unary();
        loop {
            let start = self.start_of(lhs);
            let kind = self.kind();
            if matches!(kind, T::KwElse | T::KwCatch) {
                if min > Power::Else {
                    break;
                }
                self.refuse_after_block();
                self.bump();
                // Both take a whole expression to their right, so they group from the right.
                let node = if kind == T::KwElse {
                    let otherwise = self.binary(Power::Else);
                    if matches!(
                        self.ast.node(otherwise),
                        Node::Binary { .. } | Node::Range { .. } | Node::Is { .. }
                    ) {
                        let first = Id::new(self.start_of(otherwise));
                        self.error_at(first, SyntaxErrorKind::LongFallback);
                    }
                    Node::Else {
                        value: lhs,
                        otherwise,
                    }
                } else {
                    let name = if self.eat(T::Underscore) {
                        None
                    } else if let Some(name) = self.name() {
                        Some(name)
                    } else {
                        break;
                    };
                    let handler = self.block();
                    self.block_end = self.pos;
                    Node::Catch {
                        value: lhs,
                        name,
                        handler,
                    }
                };
                lhs = self.finish(start, node);
                continue;
            }
            if let Some(limits) = Self::range_limits(kind) {
                // An index reads `a..`, which has no end, itself.
                if min > Power::Range || self.ends_open_range() {
                    break;
                }
                self.refuse_after_block();
                self.bump();
                let end = self.binary(Power::Range.tighter());
                lhs = self.finish(
                    start,
                    Node::Range {
                        start: Some(lhs),
                        end: Some(end),
                        limits,
                    },
                );
                if Self::range_limits(self.kind()).is_some() {
                    self.error(SyntaxErrorKind::ChainedRange);
                }
                continue;
            }
            if kind == T::KwIs {
                if min > Power::Comparison {
                    break;
                }
                self.refuse_after_block();
                self.refuse_not(lhs);
                self.bump();
                let pattern = self.pattern();
                lhs = self.finish(
                    start,
                    Node::Is {
                        value: lhs,
                        pattern,
                    },
                );
                self.after_comparison();
                continue;
            }
            let Some((op, power)) = Power::of(kind) else {
                break;
            };
            if power < min {
                break;
            }
            self.refuse_after_block();
            if op.is_comparison() {
                self.refuse_not(lhs);
            }
            self.bump();
            let rhs = self.binary(power.tighter());
            lhs = self.finish(start, Node::Binary { op, lhs, rhs });
            if op.is_comparison() {
                self.after_comparison();
            }
        }
        lhs
    }

    const fn range_limits(kind: T) -> Option<RangeLimits> {
        match kind {
            T::DotDot => Some(RangeLimits::HalfOpen),
            T::DotDotEq => Some(RangeLimits::Closed),
            _ => None,
        }
    }

    fn ends_open_range(&self) -> bool {
        self.at(T::DotDot) && matches!(self.nth(1), T::Comma | T::RBracket)
    }

    /// What stands in the brackets after an expression. A range there may leave an end out:
    /// `a..`, `..b` or `..=b`.
    fn index_argument(&mut self) -> NodeId {
        let start = self.pos;
        if let Some(limits) = Self::range_limits(self.kind()) {
            self.bump();
            let end = Some(self.binary(Power::Range.tighter()));
            return self.finish(
                start,
                Node::Range {
                    start: None,
                    end,
                    limits,
                },
            );
        }
        let value = self.expression();
        if !self.ends_open_range() {
            return value;
        }
        self.bump();
        self.finish(
            start,
            Node::Range {
                start: Some(value),
                end: None,
                limits: RangeLimits::HalfOpen,
            },
        )
    }

    /// Reports a `!` that `lhs`, the left side of a comparison, starts with.
    fn refuse_not(&mut self, lhs: NodeId) {
        if let Node::Unary {
            op: UnaryOp::Not, ..
        } = self.ast.node(lhs)
        {
            let not = Id::new(self.start_of(lhs));
            self.error_at(not, SyntaxErrorKind::NotBeforeComparison);
        }
    }

    /// Reports a comparison that stands right after another.
    fn after_comparison(&mut self) {
        if self.at_comparison() {
            self.error(SyntaxErrorKind::ChainedComparison);
        }
    }

    fn at_comparison(&self) -> bool {
        let kind = self.kind();
        kind == T::KwIs || Power::of(kind).is_some_and(|(next, _)| next.is_comparison())
    }

    fn unary(&mut self) -> NodeId {
        let start = self.pos;
        let op = match self.kind() {
            T::Minus => UnaryOp::Neg,
            T::Bang => UnaryOp::Not,
            T::KwDyn => {
                self.bump();
                let ty = self.nested(Self::unary);
                let marks = self.marks();
                return self.finish(start, Node::Dyn { ty, marks });
            }
            T::Star if self.nth(1) == T::KwMut => UnaryOp::DerefMut,
            T::Star => UnaryOp::Deref,
            T::Amp | T::AmpAmp if self.nth(1) == T::KwMut => UnaryOp::RefMut,
            T::Amp | T::AmpAmp => UnaryOp::Ref,
            _ => return self.postfix(),
        };
        if op == UnaryOp::Neg
            && matches!(self.nth(1), T::Int | T::Float)
            && matches!(self.nth(2), T::Dot | T::LParen | T::LBracket | T::Question)
        {
            self.error(SyntaxErrorKind::MinusBeforeNumber);
        }
        if matches!(op, UnaryOp::Neg | UnaryOp::Not) && self.nth(1) == self.kind() {
            self.error(SyntaxErrorKind::OperatorTwice);
        }
        // `&&x` is a reference to a reference: the token is one, the operators two.
        let is_double = self.at(T::AmpAmp);
        self.bump();
        if matches!(op, UnaryOp::DerefMut | UnaryOp::RefMut) {
            self.bump();
        }
        let operand = self.nested(Self::unary);
        let node = self.finish(start, Node::Unary { op, operand });
        if is_double {
            let outer = Node::Unary {
                op: UnaryOp::Ref,
                operand: node,
            };
            return self.finish(start, outer);
        }
        node
    }

    /// A primary expression and what follows it without a space of meaning: calls, brackets,
    /// fields, `.await()` and `?`.
    pub(super) fn postfix(&mut self) -> NodeId {
        let start = self.pos;
        let mut node = self.primary();
        if self.is_block(node) {
            self.block_end = self.pos;
        }
        loop {
            if matches!(self.kind(), T::LParen | T::LBracket | T::Dot | T::Question) {
                self.refuse_after_block();
            }
            let next = match self.kind() {
                T::LParen => {
                    self.bump();
                    let args = self.comma_list(T::RParen, Self::call_argument);
                    Node::Call { callee: node, args }
                }
                T::LBracket => {
                    self.refuse_empty(T::RBracket, SyntaxErrorKind::EmptyBrackets);
                    self.bump();
                    let args = self.naming_by(Naming::Pattern, |parser| {
                        parser.comma_list(T::RBracket, Self::index_argument)
                    });
                    Node::Bracket { base: node, args }
                }
                T::Dot => {
                    self.bump();
                    if self.at(T::KwAwait) {
                        node = self.awaited(start, node);
                        continue;
                    }
                    // `move` is a keyword, and the name of the operation after a dot.
                    if !matches!(self.kind(), T::Ident | T::KwMove) {
                        self.expected(Expected::Token(T::Ident));
                        break;
                    }
                    let name = self.bump();
                    Node::Field { base: node, name }
                }
                T::Question => {
                    self.bump();
                    Node::Try { value: node }
                }
                _ => break,
            };
            node = self.finish(start, next);
        }
        node
    }

    /// `.await()` after `value`, which starts at `start`, from its `await` on.
    fn awaited(&mut self, start: u32, value: NodeId) -> NodeId {
        if !matches!(self.ast.node(value), Node::Call { .. }) {
            self.error(SyntaxErrorKind::AwaitOfNoCall);
        }
        self.bump();
        if self.expect(T::LParen) {
            self.expect(T::RParen);
        }
        self.finish(start, Node::Await { value })
    }

    /// What stands in a call's parentheses: a `comptime` there is a block of the fields of a
    /// value, whatever is called.
    fn call_argument(&mut self) -> NodeId {
        if self.at(T::KwComptime) {
            self.comptime(Body::Fields)
        } else {
            self.argument()
        }
    }

    /// `name: value` or a plain expression: an argument, or a field of a tuple.
    fn argument(&mut self) -> NodeId {
        let start = self.pos;
        if self.at(T::DotDot) && matches!(self.nth(1), T::Comma | T::RParen) {
            self.bump();
            return self.finish(start, Node::Rest);
        }
        if self.at_own_word()
            && self.nth(1) == T::Ident
            && self.nth(2) == T::Colon
            && matches!(self.nth(3), T::Comma | T::RParen)
        {
            let word = self.own_word();
            let name = self.bump();
            let value = self.naming_by(Naming::Covered(word), |parser| parser.new_name(name));
            self.bump();
            return self.finish(start, Node::Labeled { name, value });
        }
        if !(self.at(T::Ident) && self.nth(1) == T::Colon) {
            return self.expression();
        }
        let name = self.bump();
        let value = if matches!(self.nth(1), T::Comma | T::RParen) {
            let value = self.new_name(name);
            self.bump();
            value
        } else {
            self.bump();
            self.expression()
        };
        self.finish(start, Node::Labeled { name, value })
    }

    fn primary(&mut self) -> NodeId {
        let start = self.pos;
        let node = match self.kind() {
            T::Ident if self.at_new_name() => {
                let name = self.bump();
                return self.new_name(name);
            }
            T::Ident => Node::Name,
            T::Underscore => Node::Wildcard,
            T::Dot if self.nth(1) == T::Ident => {
                self.bump();
                let name = self.name().expect("a name follows the dot");
                return self.finish(start, Node::VariantName { name });
            }
            T::Int => Node::Int,
            T::Float => Node::Float,
            T::Char => Node::Char,
            T::KwTrue => Node::True,
            T::KwFalse => Node::False,
            T::KwBreak => Node::Break,
            T::KwContinue => Node::Continue,
            T::StrStart | T::BlockStart => return self.string(),
            T::LParen => return self.parenthesized(),
            T::LBrace => return self.block(),
            T::KwIf => return self.conditional(Body::Statements),
            T::KwFor => return self.for_loop(Body::Statements),
            T::KwComptime => return self.comptime(Body::Statements),
            T::KwMatch => return self.match_expression(Self::arm),
            T::KwFn => return self.fn_type(),
            T::KwAsync if self.nth(1) == T::KwFn => return self.fn_type(),
            T::KwExtern => return self.extern_fn_type(),
            T::Pipe | T::PipePipe | T::KwMove | T::KwAsync => return self.closure(),
            T::LBracket => {
                self.bump();
                let items = self.comma_list(T::RBracket, Self::expression);
                return self.finish(start, Node::Array { items });
            }
            T::KwWhile => {
                self.bump();
                let condition = self.condition();
                if self.ast.node(condition) == Node::True {
                    self.error_at(Id::new(start), SyntaxErrorKind::WhileTrue);
                }
                let body = self.block();
                return self.finish(start, Node::While { condition, body });
            }
            T::KwLoop => {
                self.bump();
                let body = self.block();
                return self.finish(start, Node::Loop { body });
            }
            T::KwUnsafe => {
                self.bump();
                let body = self.block();
                return self.finish(start, Node::Unsafe { body });
            }
            T::KwWith => {
                self.bump();
                let effect = self.ty();
                self.expect(T::Eq);
                let value = self.head();
                let body = self.block();
                let with = Node::With {
                    effect,
                    value,
                    body,
                };
                return self.finish(start, with);
            }
            T::KwReturn => {
                self.bump();
                let value = self.starts_expression().then(|| self.binary(Power::Else));
                return self.finish(start, Node::Return { value });
            }
            T::KwFail => {
                self.bump();
                let value = self.binary(Power::Else);
                return self.finish(start, Node::Fail { value });
            }
            T::KwMut if self.naming == Naming::Pattern => {
                self.bump();
                let Some(name) = self.name() else {
                    return self.finish(start, Node::Error);
                };
                return self.finish(start, Node::MutBind { name });
            }
            T::KwMut | T::KwLet if self.naming != Naming::Pattern => {
                let word = self.own_word();
                return self.nested(|parser| {
                    parser
                        .covered(start, word, Self::postfix)
                        .unwrap_or_else(|| parser.finish(start, Node::Error))
                });
            }
            _ => {
                self.expected(Expected::Expression);
                return self.finish(start, Node::Error);
            }
        };
        self.bump();
        self.finish(start, node)
    }

    /// Whether the next token can start an expression: what tells `return value` from `return`.
    fn starts_expression(&self) -> bool {
        matches!(
            self.kind(),
            T::Ident
                | T::Underscore
                | T::Int
                | T::Float
                | T::Char
                | T::StrStart
                | T::BlockStart
                | T::KwTrue
                | T::KwFalse
                | T::LParen
                | T::LBracket
                | T::LBrace
                | T::KwIf
                | T::KwMatch
                | T::KwLoop
                | T::KwWhile
                | T::KwFor
                | T::KwUnsafe
                | T::KwWith
                | T::KwComptime
                | T::Pipe
                | T::PipePipe
                | T::KwMove
                | T::KwAsync
                | T::KwExtern
                | T::KwFn
                | T::KwReturn
                | T::KwBreak
                | T::KwContinue
                | T::KwFail
                | T::KwMut
                | T::KwDyn
                | T::Minus
                | T::Bang
                | T::Star
                | T::Amp
                | T::AmpAmp
        )
    }

    pub(super) fn string(&mut self) -> NodeId {
        let start = self.pos;
        let is_block = self.at(T::BlockStart);
        self.bump();
        let mark = self.scratch.len();
        loop {
            let piece_start = self.pos;
            match self.kind() {
                // A string cut off in a substitution of a block, whose next line this is.
                T::BlockLine | T::BlockEnd if !is_block => break,
                T::StrText | T::BlockText => {
                    self.bump();
                    let text = self.finish(piece_start, Node::StrText);
                    self.scratch.push(text);
                }
                T::BlockLine => {
                    self.bump();
                    let line_end = self.finish(piece_start, Node::LineEnd);
                    self.scratch.push(line_end);
                }
                T::SubstOpen => {
                    self.bump();
                    let value = self.expression();
                    let spec = self.at(T::FmtSpec).then(|| self.bump());
                    // One cut off at its line's end is the lexer's error, reported there.
                    let is_cut = matches!(
                        self.kind(),
                        T::Newline | T::Eof | T::BlockLine | T::BlockEnd
                    );
                    if !self.eat(T::SubstClose) && !is_cut {
                        self.expected(Expected::Token(T::SubstClose));
                        self.skip_until(|kind| matches!(kind, T::SubstClose | T::StrEnd));
                        self.eat(T::SubstClose);
                    }
                    let subst = self.finish(piece_start, Node::Subst { value, spec });
                    self.scratch.push(subst);
                }
                T::StrEnd | T::BlockEnd => {
                    self.bump();
                    break;
                }
                // Cut off at its line's end, which the lexer reported.
                _ => break,
            }
        }
        let pieces = self.list_finish(mark);
        self.finish(start, Node::Str { pieces })
    }

    /// `()`, `(inner)`, or a tuple: one plain expression in parentheses is itself.
    fn parenthesized(&mut self) -> NodeId {
        let start = self.pos;
        self.bump();
        if self.eat(T::RParen) {
            return self.finish(start, Node::Unit);
        }
        let fields = self.comma_list(T::RParen, Self::argument);
        let node = match *self.ast.list(fields) {
            [inner] if !matches!(self.ast.node(inner), Node::Labeled { .. } | Node::Rest) => {
                if let Some(comma) = self.last_comma() {
                    self.error_at(comma, SyntaxErrorKind::CommaInParens);
                } else if matches!(self.ast.node(inner), Node::Paren { .. }) {
                    self.error_at(Id::new(start), SyntaxErrorKind::NeedlessParens);
                }
                Node::Paren { inner }
            }
            _ => Node::Tuple { fields },
        };
        self.finish(start, node)
    }

    pub(super) fn block(&mut self) -> NodeId {
        self.nested(Self::block_unguarded)
    }

    fn block_unguarded(&mut self) -> NodeId {
        let start = self.pos;
        if !self.expect(T::LBrace) {
            return self.finish(start, Node::Error);
        }
        let mark = self.scratch.len();
        loop {
            self.skip_newlines();
            let docs = self.docs(T::Doc);
            self.stray_docs(docs);
            if matches!(self.kind(), T::RBrace | T::Eof) {
                break;
            }
            let before = self.pos;
            let statement = self.statement();
            self.scratch.push(statement);
            self.end_line();
            self.ensure_progress(before);
        }
        self.expect(T::RBrace);
        let statements = self.list_finish(mark);
        self.finish(start, Node::Block { statements })
    }

    fn body(&mut self, body: Body) -> NodeId {
        match body {
            Body::Statements => self.block(),
            Body::Members => self.members_block(),
            Body::Fields => self.fields_block(),
            Body::Arms => self.arms_block(),
        }
    }

    /// `comptime if`, `comptime for` or `comptime match`, at the `comptime`.
    pub(super) fn comptime(&mut self, body: Body) -> NodeId {
        let start = self.pos;
        self.bump();
        let inner = match self.kind() {
            T::KwIf => self.conditional(body),
            T::KwFor => self.for_loop(body),
            T::KwMatch => {
                if !matches!(body, Body::Statements) {
                    self.error(SyntaxErrorKind::ComptimeMatchInList);
                }
                self.match_expression(Self::picked_arm)
            }
            _ => {
                self.expected(Expected::Token(T::KwIf));
                return self.finish(start, Node::Error);
            }
        };
        self.finish(start, Node::Comptime { inner })
    }

    fn conditional(&mut self, body: Body) -> NodeId {
        let start = self.pos;
        self.bump();
        let condition = self.condition();
        let then = self.body(body);
        let otherwise = self.eat(T::KwElse).then(|| {
            if self.at(T::KwIf) {
                self.nested(|parser| parser.conditional(body))
            } else {
                self.body(body)
            }
        });
        let node = Node::If {
            condition,
            then,
            otherwise,
        };
        self.finish(start, node)
    }

    /// The head of an `if` or a `while`, or the guard of an arm.
    fn condition(&mut self) -> NodeId {
        if !self.at(T::KwLet) {
            return self.head();
        }
        let start = self.pos;
        self.error(SyntaxErrorKind::LetCondition);
        self.bump();
        self.pattern();
        self.expect(T::Eq);
        self.head();
        self.finish(start, Node::Error)
    }

    fn for_loop(&mut self, body: Body) -> NodeId {
        let start = self.pos;
        self.bump();
        let pattern = self.pattern();
        self.expect(T::KwIn);
        let iterable = self.head();
        let body = self.body(body);
        let node = Node::For {
            pattern,
            iterable,
            body,
        };
        self.finish(start, node)
    }

    fn match_expression(&mut self, arm: fn(&mut Self) -> NodeId) -> NodeId {
        let start = self.pos;
        self.bump();
        let scrutinees = self.commas(Self::head);
        let arms = self.brace_list(arm);
        self.finish(start, Node::Match { scrutinees, arms })
    }

    /// An arm, or a `comptime if` or `comptime for` over more of them.
    fn arm(&mut self) -> NodeId {
        if self.at(T::KwComptime) {
            return self.comptime(Body::Arms);
        }
        let start = self.pos;
        let patterns = self.commas(Self::pattern);
        let guard = self.eat(T::KwIf).then(|| self.condition());
        self.expect(T::FatArrow);
        let value = self.action();
        let arm = Node::Arm {
            patterns,
            guard,
            value,
        };
        self.finish(start, arm)
    }

    /// An arm of a `comptime match`.
    fn picked_arm(&mut self) -> NodeId {
        if self.at(T::KwComptime) {
            self.error(SyntaxErrorKind::ComptimeInPickedArms);
        }
        self.arm()
    }

    /// One item or more, a comma between them.
    fn commas(&mut self, item: fn(&mut Self) -> NodeId) -> NodeList {
        let mark = self.scratch.len();
        loop {
            let node = item(self);
            self.scratch.push(node);
            if !self.eat(T::Comma) {
                return self.list_finish(mark);
            }
        }
    }

    fn arms_block(&mut self) -> NodeId {
        self.nested(|parser| {
            let start = parser.pos;
            let arms = parser.brace_list(Self::arm);
            parser.finish(start, Node::Arms { arms })
        })
    }

    fn closure(&mut self) -> NodeId {
        let start = self.pos;
        let asyncness = self.asyncness();
        let capture = if self.eat(T::KwMove) {
            Capture::ByValue
        } else {
            Capture::ByRef
        };
        let params = if self.eat(T::PipePipe) {
            NodeList::EMPTY
        } else if self.eat(T::Pipe) {
            self.comma_list(T::Pipe, Self::closure_param)
        } else {
            self.expected(Expected::Token(T::Pipe));
            return self.finish(start, Node::Error);
        };
        let body = self.action();
        let node = Node::Closure {
            asyncness,
            capture,
            params,
            body,
        };
        self.finish(start, node)
    }

    fn closure_param(&mut self) -> NodeId {
        let start = self.pos;
        let pattern = self.nested(Self::postfix);
        // A type here stops before the `|` that closes the parameters.
        let ty = self
            .eat(T::Colon)
            .then(|| self.binary(Power::BitOr.tighter()));
        self.finish(start, Node::ClosureParam { pattern, ty })
    }

    /// `async`, or nothing, before a closure or a function type.
    fn asyncness(&mut self) -> Asyncness {
        if self.eat(T::KwAsync) {
            Asyncness::Async
        } else {
            Asyncness::Plain
        }
    }

    fn fn_type(&mut self) -> NodeId {
        let start = self.pos;
        let asyncness = self.asyncness();
        self.bump();
        let params = if self.expect(T::LParen) {
            self.comma_list(T::RParen, Self::fn_type_param)
        } else {
            NodeList::EMPTY
        };
        // The result is read from the prefix operators down, so a `+` after it is the
        // function type's own.
        let ret = self.eat(T::Arrow).then(|| self.binary(Power::Prefix));
        self.refuse_unit(ret);
        let from = self.from(ret);
        let uses = self.uses(UsesOf::FnType);
        let marks = self.marks();
        let fn_type = Node::FnType {
            asyncness,
            params,
            ret,
            from,
            uses,
            marks,
        };
        self.finish(start, fn_type)
    }

    fn extern_fn_type(&mut self) -> NodeId {
        let start = self.pos;
        self.bump();
        if !self.expect(T::KwFn) {
            return self.finish(start, Node::Error);
        }
        let params = if self.expect(T::LParen) {
            self.comma_list(T::RParen, Self::ty)
        } else {
            NodeList::EMPTY
        };
        let ret = self.eat(T::Arrow).then(|| self.binary(Power::Prefix));
        self.refuse_unit(ret);
        self.finish(start, Node::ExternFnType { params, ret })
    }

    fn fn_type_param(&mut self) -> NodeId {
        if self.at(T::Ident) && self.nth(1) == T::Colon {
            self.param()
        } else {
            self.ty()
        }
    }
}
