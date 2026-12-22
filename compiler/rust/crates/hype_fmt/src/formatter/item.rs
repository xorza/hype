use alloc::string::String;
use alloc::vec::Vec;
use core::mem;

use hype_collections::index;
use hype_syntax::{Node, NodeId, NodeList, TokenKind as T};

use crate::formatter::list::Brackets;
use crate::formatter::{Formatter, Place};
use crate::layout::{GroupKind, Mark, Op};

impl Formatter<'_> {
    pub(super) fn file(&mut self, docs: NodeList, items: NodeList) {
        let items = self.list(items);
        self.docs(docs);
        if !docs.is_empty() && !items.is_empty() {
            self.line_end();
        }
        self.items(items);
    }

    /// Items, each from a line of its own.
    fn items(&mut self, items: &[NodeId]) {
        // The `use` lines of the run being written, each by its path and its ops.
        let mut run: Vec<(String, Vec<Op>)> = Vec::new();
        for (nth, &item) in items.iter().enumerate() {
            if nth > 0 {
                self.line_end();
            }
            let Node::Use { path } = self.node(item) else {
                self.item(item);
                continue;
            };
            // A comment above it is not its own: it stays above the run it starts.
            self.comments();
            let start = self.layout.at();
            self.item(item);
            self.trailing();
            run.push((self.path_text(path), self.layout.take_from(start)));
            let goes_on = items
                .get(nth + 1)
                .is_some_and(|&next| matches!(self.node(next), Node::Use { .. }))
                && !self.is_commented()
                && !self.gap.is_blank_next();
            // The line ends between them are written with the run.
            if goes_on {
                continue;
            }
            run.sort_by(|(a, _), (b, _)| a.cmp(b));
            for (nth, (_, ops)) in mem::take(&mut run).into_iter().enumerate() {
                if nth > 0 {
                    self.layout.push(Op::Hard { is_blank: false });
                }
                for op in ops {
                    self.layout.push(op);
                }
            }
        }
    }

    /// A path with nothing between its tokens: what `use` lines are sorted by.
    fn path_text(&self, path: NodeId) -> String {
        let (first, last) = self.ast.token_range(path);
        let tokens = self.ast.tokens();
        tokens
            .ids()
            .skip(index::to_usize(first.index()))
            .take_while(|id| id.index() <= last.index())
            .filter(|&id| tokens.get(id).kind != T::Newline)
            .map(|id| tokens.text(self.text, id))
            .collect()
    }

    /// Lines of documentation, each ended: no blank line stands between two of them, nor
    /// before what they are of.
    fn docs(&mut self, docs: NodeList) {
        for _ in self.list(docs) {
            self.take_any();
            self.layout.push(Op::Hard { is_blank: false });
        }
    }

    /// The attributes of an item, a line each.
    fn attributes(&mut self, attributes: NodeList) {
        for &attribute in self.list(attributes) {
            self.attribute(attribute);
            self.trailing();
            self.layout.push(Op::Hard { is_blank: false });
        }
    }

    /// The attributes of a field, a variant or a generic parameter, on its line.
    fn inline_attributes(&mut self, attributes: NodeList) {
        for &attribute in self.list(attributes) {
            self.attribute(attribute);
            self.space();
        }
    }

    fn attribute(&mut self, attribute: NodeId) {
        let Node::Attribute { value } = self.node(attribute) else {
            unreachable!("a list of attributes holds nothing else");
        };
        self.take(T::At);
        self.value(value);
    }

    /// An item. A statement that is none, which the checker refuses, is one here too.
    pub(super) fn item(&mut self, item: NodeId) {
        match self.node(item) {
            Node::Fn {
                docs,
                attributes,
                generics,
                params,
                variadic,
                ret,
                uses,
                body,
                ..
            } => {
                self.docs(docs);
                self.attributes(attributes);
                let mark = self.open();
                while self.kind() != T::KwFn {
                    self.take_any();
                    self.space();
                }
                self.word(T::KwFn);
                self.take(T::Ident);
                self.generics(generics);
                self.params(self.list(params), variadic.is_some());
                self.signature_end(ret, uses);
                self.close(mark, None);
                if let Some(body) = body {
                    self.space();
                    self.block(body, Place::Statement);
                }
            }
            Node::Struct {
                docs,
                attributes,
                generics,
                members,
                ..
            } => {
                self.type_head(docs, attributes, T::KwStruct, generics);
                self.space();
                self.members(self.list(members));
            }
            Node::Enum {
                docs,
                attributes,
                generics,
                variants,
                ..
            } => {
                self.type_head(docs, attributes, T::KwEnum, generics);
                self.space();
                let variants = self.list(variants);
                self.comma_list(T::LBrace, variants, Brackets::Braces, Self::variant);
            }
            Node::Trait {
                docs,
                attributes,
                generics,
                bounds,
                items,
                ..
            } => {
                self.type_head(docs, attributes, T::KwTrait, generics);
                self.annotation(bounds);
                self.item_body(items);
            }
            Node::Effect {
                docs,
                attributes,
                generics,
                items,
                ..
            } => {
                self.type_head(docs, attributes, T::KwEffect, generics);
                self.item_body(items);
            }
            Node::Impl {
                docs,
                attributes,
                generics,
                implemented,
                ty,
                items,
                ..
            } => {
                self.docs(docs);
                self.attributes(attributes);
                if self.eat(T::KwUnsafe) {
                    self.space();
                }
                self.take(T::KwImpl);
                self.generics(generics);
                self.space();
                if let Some(implemented) = implemented {
                    self.value(implemented);
                    self.space();
                    self.word(T::KwFor);
                }
                self.value(ty);
                self.item_body(items);
            }
            Node::AssocType { docs, ty, .. } => {
                self.docs(docs);
                self.word(T::Ident);
                self.take(T::Ident);
                if let Some(ty) = ty {
                    self.space();
                    self.word(T::Eq);
                    self.value(ty);
                }
            }
            Node::Use { path } => {
                self.word(T::KwUse);
                self.value(path);
            }
            Node::ComptimeLet {
                docs,
                attributes,
                ty,
                value,
                ..
            } => {
                self.docs(docs);
                self.attributes(attributes);
                if self.eat(T::KwPub) {
                    self.space();
                }
                self.word(T::KwComptime);
                self.take(T::Ident);
                self.annotation(ty);
                self.space();
                self.assigned(T::Eq, value);
            }
            _ => self.statement(item, Place::Statement),
        }
    }

    /// What starts a struct, an enum, a trait or an effect, up to its generic parameters.
    fn type_head(&mut self, docs: NodeList, attributes: NodeList, keyword: T, generics: NodeList) {
        self.docs(docs);
        self.attributes(attributes);
        if self.eat(T::KwPub) {
            self.space();
        }
        self.word(keyword);
        self.take(T::Ident);
        self.generics(generics);
    }

    /// `: ty`, or nothing.
    pub(super) fn annotation(&mut self, ty: Option<NodeId>) {
        if let Some(ty) = ty {
            self.word(T::Colon);
            self.value(ty);
        }
    }

    /// The items of an `impl`, a `trait` or an `effect` in their braces, a line each at least.
    fn item_body(&mut self, items: NodeList) {
        self.space();
        self.take(T::LBrace);
        let items = self.list(items);
        if items.is_empty() {
            self.empty(Brackets::Lines);
            return;
        }
        let mark = self.layout.open(GroupKind::Whole);
        self.start_list(Brackets::Lines);
        self.items(items);
        self.end_list(Brackets::Lines);
        self.close(mark, None);
        self.take(T::RBrace);
    }

    fn generics(&mut self, generics: NodeList) {
        // `[]` is no generic parameter, and is not written.
        let generics = self.list(generics);
        if !generics.is_empty() {
            let brackets = Brackets::Tight;
            self.comma_list(T::LBracket, generics, brackets, Self::generic_param);
        } else if self.kind() == T::LBracket {
            self.take_any();
            self.empty(Brackets::Tight);
        }
    }

    fn generic_param(&mut self, param: NodeId) -> Option<Mark> {
        match self.node(param) {
            Node::TypeParam {
                attributes,
                bound,
                default,
                ..
            } => {
                self.inline_attributes(attributes);
                self.take(T::Ident);
                self.annotation(bound);
                if let Some(default) = default {
                    self.space();
                    self.word(T::Eq);
                    self.value(default);
                }
            }
            Node::ValueParam { ty, .. } => {
                self.word(T::KwComptime);
                self.take(T::Ident);
                self.annotation(Some(ty));
            }
            _ => unreachable!("a list of generic parameters holds nothing else"),
        }
        None
    }

    /// The parameters of a function, whose line ends are its signature's.
    fn params(&mut self, params: &[NodeId], is_variadic: bool) {
        self.take(T::LParen);
        if params.is_empty() && !is_variadic {
            self.empty(Brackets::Tight);
            return;
        }
        let brackets = Brackets::Tight;
        if is_variadic {
            self.start_list(brackets);
            for &param in params {
                self.param(param);
                self.take(T::Comma);
                self.between(brackets);
            }
            self.take(T::DotDotDot);
            self.skip_comma();
            self.end_list(brackets);
        } else {
            self.comma_items(params, brackets, |formatter, param| {
                formatter.param(param);
                None
            });
        }
        self.take(T::RParen);
    }

    fn param(&mut self, param: NodeId) {
        let Node::Param { ty, .. } = self.node(param) else {
            unreachable!("a list of parameters holds nothing else");
        };
        if self.eat(T::KwMut) {
            self.space();
        }
        self.take(T::Ident);
        self.annotation(Some(ty));
    }

    /// `-> ty uses effects`, or what there is of it.
    pub(super) fn signature_end(&mut self, ret: Option<NodeId>, uses: NodeList) {
        if let Some(ret) = ret {
            self.space();
            self.word(T::Arrow);
            self.value(ret);
        }
        let uses = self.list(uses);
        if uses.is_empty() {
            return;
        }
        self.space();
        let mark = self.open();
        self.word(T::KwUses);
        self.indent();
        for (nth, &used) in uses.iter().enumerate() {
            if nth > 0 {
                self.take(T::Comma);
                self.line(true);
            }
            let Node::UsedEffect { effect, .. } = self.node(used) else {
                unreachable!("a list of effects holds nothing else");
            };
            if matches!(self.kind(), T::KwImpl | T::KwDyn) {
                self.take_any();
                self.space();
            }
            self.value(effect);
        }
        self.dedent();
        self.close(mark, None);
    }

    /// The fields of a struct or a variant in their braces.
    fn members(&mut self, members: &[NodeId]) {
        self.comma_list(T::LBrace, members, Brackets::Braces, Self::member);
    }

    /// A field, or a `comptime` block of more of them.
    pub(super) fn member(&mut self, member: NodeId) -> Option<Mark> {
        let Node::FieldDecl {
            docs,
            attributes,
            name,
            ty,
            ..
        } = self.node(member)
        else {
            return self.expression(member, Place::Value);
        };
        self.docs(docs);
        self.inline_attributes(attributes);
        if self.eat(T::KwPub) {
            self.space();
        }
        self.value(name);
        self.annotation(Some(ty));
        None
    }

    fn variant(&mut self, variant: NodeId) -> Option<Mark> {
        let Node::Variant {
            docs,
            attributes,
            fields,
            ..
        } = self.node(variant)
        else {
            unreachable!("a list of variants holds nothing else");
        };
        self.docs(docs);
        self.inline_attributes(attributes);
        self.take(T::Ident);
        if self.kind() == T::LBrace {
            self.space();
            self.members(self.list(fields));
        }
        None
    }

    /// `= value`, from the `=` or another operator of the kind: the value starts a line of its
    /// own where it would not even start on this one.
    pub(super) fn assigned(&mut self, op: T, value: NodeId) -> Option<Mark> {
        self.take(op);
        if self.is_in_subst {
            self.space();
            return self.expression(value, Place::Value);
        }
        let mark = self.layout.open(GroupKind::Head);
        let is_commented = self.is_commented();
        self.indent();
        self.line(true);
        let tail = self.expression(value, Place::Value);
        self.dedent();
        self.close(mark, None);
        if is_commented {
            self.layout.break_group(mark);
        }
        tail
    }

    /// Whether a statement of a block is an item, or the `comptime` binding both have.
    pub(super) const fn is_item(node: Node) -> bool {
        matches!(
            node,
            Node::Fn { .. }
                | Node::Struct { .. }
                | Node::Enum { .. }
                | Node::Trait { .. }
                | Node::Effect { .. }
                | Node::Impl { .. }
                | Node::AssocType { .. }
                | Node::Use { .. }
                | Node::ComptimeLet { .. }
        )
    }
}
