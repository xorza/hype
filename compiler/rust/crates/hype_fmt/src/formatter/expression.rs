use hype_syntax::{BinaryOp, Node, NodeId, NodeList, TokenId, TokenKind as T};

use crate::formatter::list::Brackets;
use crate::formatter::{Formatter, Place};
use crate::layout::{Mark, Op};

/// How far the lines of a sum of terms stand in after the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TermIndent {
    /// The alternatives of a pattern: each is one, as the first.
    None,
    One,
    /// Before a `{`, whose block stands one level in: the terms are told from its statements.
    Two,
}

impl Formatter<'_> {
    /// A statement of a block, or an item in one.
    pub(super) fn statement(&mut self, statement: NodeId, place: Place) {
        let node = self.node(statement);
        if Self::is_item(node) {
            self.item(statement);
            return;
        }
        match node {
            Node::Let { pattern, ty, value } => {
                if self.eat(T::KwLet) {
                    self.space();
                }
                self.value(pattern);
                self.annotation(ty);
                self.space();
                self.assigned(T::Eq, value);
            }
            Node::Defer { value } => {
                self.word(T::KwDefer);
                self.value(value);
            }
            _ => {
                self.expression(statement, place);
            }
        }
    }

    /// An expression, a type or a pattern whose value is taken.
    pub(super) fn value(&mut self, value: NodeId) {
        self.expression(value, Place::Value);
    }

    /// An expression, a type or a pattern. The group it ends with, where that is a block: what
    /// stands before the block may stay on its line.
    pub(super) fn expression(&mut self, id: NodeId, place: Place) -> Option<Mark> {
        match self.node(id) {
            Node::Str { pieces } => return self.string(pieces),
            Node::Paren { inner } => {
                self.take(T::LParen);
                self.value(inner);
                // `(a,)` is `a` in parentheses, and no tuple.
                self.skip_comma();
                self.take(T::RParen);
            }
            Node::Tuple { fields } => {
                let fields = self.list(fields);
                self.comma_list(T::LParen, fields, Brackets::Tight, Self::argument);
            }
            Node::Array { items } => {
                let items = self.list(items);
                let brackets = if items.iter().all(|&item| self.is_short(item)) {
                    Brackets::Filled
                } else {
                    Brackets::Tight
                };
                self.comma_list(T::LBracket, items, brackets, Self::argument);
            }
            Node::Block { .. } => return Some(self.block(id, place)),
            Node::Unsafe { body } => {
                self.word(T::KwUnsafe);
                return Some(self.block(body, Place::Value));
            }
            Node::If { .. } => {
                let mark = self.open();
                self.conditional(id, place);
                self.close(mark, None);
                return Some(mark);
            }
            Node::Match { scrutinee, arms } => {
                self.word(T::KwMatch);
                self.head(scrutinee);
                self.space();
                let arms = self.list(arms);
                let list = self.comma_list(T::LBrace, arms, Brackets::Lines, Self::arm);
                return list.group;
            }
            Node::While { condition, body } => {
                self.word(T::KwWhile);
                self.head(condition);
                self.space();
                return Some(self.block(body, Place::Statement));
            }
            Node::Loop { body } => {
                self.word(T::KwLoop);
                return Some(self.block(body, Place::Statement));
            }
            Node::For {
                pattern,
                iterable,
                body,
            } => {
                self.word(T::KwFor);
                self.value(pattern);
                self.space();
                self.word(T::KwIn);
                self.head(iterable);
                self.space();
                let mark = self.open();
                self.body(body, Place::Statement);
                self.close(mark, None);
                return Some(mark);
            }
            Node::Comptime { inner } => {
                self.word(T::KwComptime);
                return self.expression(inner, place);
            }
            Node::With {
                effect,
                value,
                body,
            } => {
                self.word(T::KwWith);
                self.value(effect);
                self.space();
                self.word(T::Eq);
                self.head(value);
                self.space();
                return Some(self.block(body, place));
            }
            Node::Closure { params, body, .. } => return self.closure(params, body),
            Node::Return { value } => {
                self.take(T::KwReturn);
                if let Some(value) = value {
                    self.space();
                    self.value(value);
                }
            }
            Node::Fail { value } => {
                self.word(T::KwFail);
                self.value(value);
            }
            Node::Await { value } => {
                self.word(T::KwAwait);
                self.value(value);
            }
            Node::Unary { operand, .. } => {
                // `&&` is the token of two operators, the one in the other.
                if self.first(operand) != self.first(id) {
                    self.take_any();
                    if self.eat(T::KwMut) {
                        self.space();
                    }
                }
                return self.expression(operand, Place::Value);
            }
            Node::Dyn { ty, marks } => {
                self.word(T::KwDyn);
                self.value(ty);
                self.marks(marks);
            }
            Node::Binary { op, lhs, rhs } => return self.binary(id, op, lhs, rhs),
            Node::Else { value, otherwise } => {
                self.value(value);
                self.space();
                return self.assigned(T::KwElse, otherwise);
            }
            Node::Catch { value, handler, .. } => {
                self.value(value);
                self.space();
                self.word(T::KwCatch);
                self.word(T::Ident);
                return Some(self.block(handler, Place::Value));
            }
            Node::Try { .. } | Node::Call { .. } | Node::Bracket { .. } | Node::Field { .. } => {
                self.postfix(id);
            }
            Node::FnType {
                params,
                ret,
                uses,
                marks,
                ..
            } => {
                if self.eat(T::KwAsync) {
                    self.space();
                }
                self.take(T::KwFn);
                let params = self.list(params);
                self.comma_list(T::LParen, params, Brackets::Tight, Self::argument);
                self.returned(ret);
                if !uses.is_empty() {
                    self.space();
                    self.uses(uses);
                }
                self.marks(marks);
            }
            Node::MutBind { .. } => {
                self.word(T::KwMut);
                self.take(T::Ident);
            }
            Node::Name
            | Node::Int
            | Node::Float
            | Node::Char
            | Node::True
            | Node::False
            | Node::Break
            | Node::Continue
            | Node::Wildcard => self.take_any(),
            Node::Unit => {
                self.take(T::LParen);
                self.take(T::RParen);
            }
            node => unreachable!("{node:?} is no expression"),
        }
        None
    }

    /// Whether an item of an array is a number or a character: a table of them is read by its
    /// place in the table, and an item a line would make it many screens long.
    fn is_short(&self, item: NodeId) -> bool {
        match self.node(item) {
            Node::Unary { operand, .. } => self.is_short(operand),
            node => matches!(node, Node::Int | Node::Float | Node::Char),
        }
    }

    /// `+ Send + Sync`, or nothing.
    fn marks(&mut self, marks: NodeList) {
        for _ in self.list(marks) {
            self.space();
            self.word(T::Plus);
            self.take(T::Ident);
        }
    }

    /// An argument, a field of a tuple or an item of an array.
    pub(super) fn argument(&mut self, argument: NodeId) -> Option<Mark> {
        match self.node(argument) {
            Node::Labeled { value, .. } => {
                self.take(T::Ident);
                self.assigned(T::Colon, value)
            }
            // One that starts as a statement does is read as one, from a line of its own.
            Node::If { .. }
            | Node::For { .. }
            | Node::While { .. }
            | Node::Loop { .. }
            | Node::With { .. } => {
                self.value(argument);
                None
            }
            _ => self.expression(argument, Place::Value),
        }
    }

    /// `f.name: value`, or a `comptime` block of more of them.
    fn field_value(&mut self, field: NodeId) -> Option<Mark> {
        let Node::FieldValue { name, value } = self.node(field) else {
            return self.expression(field, Place::Value);
        };
        self.value(name);
        self.assigned(T::Colon, value)
    }

    /// `pattern => value`, or a `comptime` block of more arms.
    fn arm(&mut self, arm: NodeId) -> Option<Mark> {
        let Node::Arm { pattern, value } = self.node(arm) else {
            return self.expression(arm, Place::Value);
        };
        if let Node::Binary {
            op: BinaryOp::BitOr,
            ..
        } = self.node(pattern)
        {
            self.terms(pattern, TermIndent::None);
        } else {
            self.value(pattern);
        }
        self.space();
        self.assigned(T::FatArrow, value)
    }

    /// The expression before the `{` of a construct.
    fn head(&mut self, head: NodeId) {
        match self.node(head) {
            Node::LetCondition { pattern, value } => {
                self.word(T::KwLet);
                self.value(pattern);
                self.space();
                self.word(T::Eq);
                self.head(value);
            }
            Node::Binary { op, .. } if level(op) != Level::Range => {
                self.terms(head, TermIndent::Two);
            }
            _ => self.value(head),
        }
    }

    /// `if` and each `else` after it, whose line ends are the group's around them, so all of
    /// its blocks break or none does.
    fn conditional(&mut self, mut id: NodeId, place: Place) {
        while let Node::If {
            condition,
            then,
            otherwise,
        } = self.node(id)
        {
            self.word(T::KwIf);
            self.head(condition);
            self.space();
            self.body(then, place);
            let Some(otherwise) = otherwise else { return };
            self.space();
            self.word(T::KwElse);
            id = otherwise;
        }
        self.body(id, place);
    }

    /// What stands in the braces of an `if` or a `for`: statements, or more of the list around
    /// a `comptime` one. Its line ends are the group's around it.
    fn body(&mut self, body: NodeId, place: Place) {
        let (items, brackets, item): (_, _, fn(&mut Self, NodeId) -> Option<Mark>) =
            match self.node(body) {
                Node::Members { members } => (members, Brackets::Braces, Self::member),
                Node::Fields { fields } => (fields, Brackets::Braces, Self::field_value),
                Node::Arms { arms } => (arms, Brackets::Lines, Self::arm),
                Node::Block { statements } => {
                    self.statements(statements, place);
                    return;
                }
                _ => unreachable!("a body is a block or a list in braces"),
            };
        let items = self.list(items);
        self.take(T::LBrace);
        if items.is_empty() {
            self.empty(brackets);
            return;
        }
        self.comma_items(items, brackets, item);
        self.take(T::RBrace);
    }

    /// A block as a group of its own.
    pub(super) fn block(&mut self, block: NodeId, place: Place) -> Mark {
        let Node::Block { statements } = self.node(block) else {
            unreachable!("the grammar has a block here");
        };
        let mark = self.open();
        self.statements(statements, place);
        self.close(mark, None);
        mark
    }

    /// Statements in their braces, whose line ends are the group's around them: they are
    /// always taken but where one expression gives the block its value.
    fn statements(&mut self, statements: NodeList, place: Place) {
        let statements = self.list(statements);
        self.take(T::LBrace);
        let Some((&last, before)) = statements.split_last() else {
            self.empty(Brackets::Braces);
            return;
        };
        let node = self.node(last);
        let is_expression =
            !Self::is_item(node) && !matches!(node, Node::Let { .. } | Node::Defer { .. });
        let brackets = if before.is_empty() && is_expression && place == Place::Value {
            Brackets::Braces
        } else {
            Brackets::Lines
        };
        self.start_list(brackets);
        for &statement in before {
            self.statement(statement, Place::Statement);
            self.line_end();
        }
        self.statement(last, self.last_place(last));
        self.end_list(brackets);
        self.take(T::RBrace);
    }

    /// Whether the last statement of a block gives the block its value: an `if` with no
    /// `else` has none.
    fn last_place(&self, last: NodeId) -> Place {
        let inner = match self.node(last) {
            Node::Comptime { inner } => self.node(inner),
            node => node,
        };
        if let Node::If {
            otherwise: None, ..
        } = inner
        {
            Place::Statement
        } else {
            Place::Value
        }
    }

    fn closure(&mut self, params: NodeList, body: NodeId) -> Option<Mark> {
        for word in [T::KwAsync, T::KwMove] {
            if self.eat(word) {
                self.space();
            }
        }
        if !self.eat(T::PipePipe) {
            self.take(T::Pipe);
            let params = self.list(params);
            for (nth, &param) in params.iter().enumerate() {
                if nth > 0 {
                    self.word(T::Comma);
                }
                let Node::ClosureParam { pattern, ty } = self.node(param) else {
                    unreachable!("a list of closure parameters holds nothing else");
                };
                self.value(pattern);
                self.annotation(ty);
            }
            self.skip_comma();
            self.take(T::Pipe);
        }
        self.space();
        self.expression(body, Place::Value)
    }

    fn binary(&mut self, id: NodeId, op: BinaryOp, lhs: NodeId, rhs: NodeId) -> Option<Mark> {
        match level(op) {
            Level::Assignment => {
                self.value(lhs);
                self.space();
                self.assigned(self.kind(), rhs)
            }
            Level::Range => {
                self.value(lhs);
                self.take_any();
                self.expression(rhs, Place::Value)
            }
            _ => self.terms(id, TermIndent::One),
        }
    }

    /// The terms of a chain of operators of one level, a line end after each operator: all of
    /// them are taken or none is.
    fn terms(&mut self, id: NodeId, indent: TermIndent) -> Option<Mark> {
        let Node::Binary { op, .. } = self.node(id) else {
            unreachable!("the caller saw an operator");
        };
        let levels = match indent {
            TermIndent::None => 0,
            TermIndent::One => 1,
            TermIndent::Two => 2,
        };
        let mark = self.open();
        let tail = self.terms_from(id, level(op), levels);
        self.layout.push(Op::Dedent(levels));
        self.close(mark, tail);
        tail
    }

    fn terms_from(&mut self, id: NodeId, of: Level, levels: u8) -> Option<Mark> {
        match self.node(id) {
            Node::Binary { op, lhs, rhs } if level(op) == of => {
                self.terms_from(lhs, of, levels);
                if !matches!(self.node(lhs), Node::Binary { op, .. } if level(op) == of) {
                    self.layout.push(Op::Indent(levels));
                }
                self.space();
                self.take_any();
                self.line(true);
                self.expression(rhs, Place::Value)
            }
            _ => self.expression(id, Place::Value),
        }
    }

    /// Calls, brackets, fields and `?` after what they are of. Where two calls or more follow
    /// a dot, each dot after the first name may start a line, and all of them do or none.
    fn postfix(&mut self, id: NodeId) {
        let start = self.links.len();
        let mut base = id;
        while let Node::Call { callee: inner, .. }
        | Node::Bracket { base: inner, .. }
        | Node::Field { base: inner, .. }
        | Node::Try { value: inner } = self.node(base)
        {
            self.links.push(base);
            base = inner;
        }
        self.links[start..].reverse();
        let end = self.links.len();
        let first_dot = self.first_dot(start, base);

        let mark = first_dot.map(|_| self.open());
        self.value(base);
        let mut tail = None;
        for at in start..end {
            if first_dot == Some(at) {
                self.indent();
            }
            match self.node(self.links[at]) {
                Node::Call { args, .. } => {
                    let args = self.list(args);
                    let list = self.comma_list(T::LParen, args, Brackets::Tight, Self::argument);
                    tail = list.tail;
                }
                Node::Bracket { args, .. } => {
                    let args = self.list(args);
                    self.comma_list(T::LBracket, args, Brackets::Tight, Self::argument);
                    tail = None;
                }
                Node::Field { .. } => {
                    if first_dot.is_some_and(|first| first <= at) {
                        self.line(false);
                    }
                    self.take(T::Dot);
                    self.take_any();
                    tail = None;
                }
                Node::Try { .. } => self.take(T::Question),
                _ => unreachable!("only what follows an expression is a link"),
            }
        }
        if let Some(mark) = mark {
            self.dedent();
            self.close(mark, tail);
        }
        self.links.truncate(start);
    }

    /// The first of the links from `start` on whose dot may start a line, where the chain is
    /// one of calls. The names before the first call stay together, and a type's name stays
    /// with the call of its function: `Vec.new(heap)`.
    fn first_dot(&self, start: usize, base: NodeId) -> Option<usize> {
        let links = &self.links[start..];
        let is_dot = |at: usize| matches!(links.get(at), Some(&link) if matches!(self.node(link), Node::Field { .. }));
        let is_call = |at: usize| matches!(links.get(at), Some(&link) if matches!(self.node(link), Node::Call { .. }));
        let is_method = |&at: &usize| is_dot(at) && is_call(at + 1);
        let mut methods = (0..links.len()).filter(is_method);
        let (first, _) = (methods.next()?, methods.next()?);
        let name = match first.checked_sub(1).map(|before| self.node(links[before])) {
            None if matches!(self.node(base), Node::Name) => Some(self.first(base)),
            Some(Node::Field { name, .. }) => Some(name),
            _ => None,
        };
        let is_type = name.is_some_and(|name| self.is_type_name(name));
        let dot = if is_type {
            // The next dot after the function's call; there is one, the second method's.
            (first + 2..links.len()).find(|&at| is_dot(at))?
        } else {
            first
        };
        Some(start + dot)
    }

    fn is_type_name(&self, name: TokenId) -> bool {
        let name = self.ast.tokens().text(self.text, name);
        name.starts_with(char::is_uppercase)
    }

    /// A string, or a block of text, whose lines stand one level in.
    fn string(&mut self, pieces: NodeList) -> Option<Mark> {
        let pieces = self.list(pieces);
        if self.eat(T::StrStart) {
            for &piece in pieces {
                self.piece(piece);
            }
            self.take(T::StrEnd);
            return None;
        }
        self.take(T::BlockStart);
        let mark = self.open();
        self.indent();
        if !pieces.is_empty() {
            self.layout.push(Op::TextLine);
        }
        for &piece in pieces {
            self.piece(piece);
        }
        // The line end before the closing quotes is none of the text's.
        self.layout.push(Op::TextLine);
        self.take(T::BlockEnd);
        self.dedent();
        self.close(mark, None);
        Some(mark)
    }

    fn piece(&mut self, piece: NodeId) {
        match self.node(piece) {
            Node::StrText => self.take_any(),
            Node::LineEnd => {
                self.layout.push(Op::TextLine);
                self.pass();
            }
            Node::Subst { value, spec } => {
                self.take(T::SubstOpen);
                let is_in_subst = self.is_in_subst;
                self.is_in_subst = true;
                self.value(value);
                self.is_in_subst = is_in_subst;
                if spec.is_some() {
                    self.take(T::FmtSpec);
                }
                self.take(T::SubstClose);
            }
            _ => unreachable!("a string holds nothing else"),
        }
    }
}

/// The operators that make one chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Product,
    Sum,
    Shift,
    BitAnd,
    BitXor,
    BitOr,
    Comparison,
    And,
    Or,
    Range,
    Assignment,
}

const fn level(op: BinaryOp) -> Level {
    match op {
        BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => Level::Product,
        BinaryOp::Add | BinaryOp::Sub => Level::Sum,
        BinaryOp::Shl | BinaryOp::Shr => Level::Shift,
        BinaryOp::BitAnd => Level::BitAnd,
        BinaryOp::BitXor => Level::BitXor,
        BinaryOp::BitOr => Level::BitOr,
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            Level::Comparison
        }
        BinaryOp::And => Level::And,
        BinaryOp::Or => Level::Or,
        BinaryOp::Range | BinaryOp::RangeInclusive => Level::Range,
        BinaryOp::Assign
        | BinaryOp::AddAssign
        | BinaryOp::SubAssign
        | BinaryOp::MulAssign
        | BinaryOp::DivAssign
        | BinaryOp::RemAssign
        | BinaryOp::BitAndAssign
        | BinaryOp::BitOrAssign
        | BinaryOp::BitXorAssign
        | BinaryOp::ShlAssign
        | BinaryOp::ShrAssign => Level::Assignment,
    }
}
