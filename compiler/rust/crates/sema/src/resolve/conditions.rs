//! Reads the conditions items stand under, and what a condition of a body makes known.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use collections::index;

use syntax::{BinaryOp, Node, NodeId, NodeList, TestKind, TokenId, UnaryOp};
use target::{Arch, Os};

use crate::program::condition::{ConditionId, Conditions, Fact, Stated, Under};
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::SemaError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::impl_block::{ImplBlock, ImplOf};
use crate::program::lang::LangItem;
use crate::program::module::{Entity, ModuleId};
use crate::program::reported::Reported;
use crate::resolve::Resolver;

/// What of the target is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Arch,
    Os,
}

/// What `test` is where something is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestIs {
    /// Whether the tests are built, in a condition.
    Word,
    /// A name like any other, in what a binding holds and what a `comptime match` is of.
    Name,
}

impl Resolver<'_> {
    /// Reads the condition of every file, every `impl` block and every definition: the ones in
    /// their scope are known, and no type is read yet.
    pub(crate) fn conditions(&mut self) {
        for module in self.program.modules.ids() {
            self.enter(module);
            // A package's options are its manifest, and there in every build.
            if let Node::File {
                when: Some(when), ..
            } = self.node(self.program.asts[self.file].root())
            {
                let condition = self.stated(when, Under::Module);
                self.program.conditions.set_module(module, condition);
            }
        }
        for block in self.program.impls.ids() {
            let ImplBlock { module, node, of } = self.program.impls[block];
            self.enter(module);
            if let ImplOf::Trait {
                derived: Some(def), ..
            } = of
            {
                self.known = self.program.condition_of(def);
                self.program.conditions.set_impl(block, self.known);
            } else if let Node::Impl {
                when: Some(when), ..
            } = self.node(node)
            {
                if let ImplOf::Trait { .. } = of {
                    let at = self.at(when);
                    self.error(SemaError::Resolve(ResolveError::WhenOfPart { at }));
                    continue;
                }
                let stated = self.stated(when, Under::Block);
                let condition = self.program.conditions.and(self.known, stated);
                self.program.conditions.set_impl(block, condition);
            }
        }
        for def in self.program.defs.ids() {
            self.def_condition(def);
        }
        for item in LangItem::ALL {
            if let Some(def) = self.program.lang.get(item) {
                self.always(def);
            }
        }
    }

    fn def_condition(&mut self, def: DefId) {
        let Def {
            module,
            node,
            parent,
            kind,
            ..
        } = self.program.defs[def];
        self.enter(module);
        let ast = &self.program.asts[self.file];
        let when = match ast.node(node) {
            Node::Fn { when, .. }
            | Node::Test { when, .. }
            | Node::Struct { when, .. }
            | Node::Enum { when, .. }
            | Node::Trait { when, .. }
            | Node::Effect { when, .. }
            | Node::ComptimeLet { when, .. } => when,
            _ => None,
        };
        let is_part = match parent {
            Parent::Trait(_) => true,
            Parent::Impl(block) => matches!(self.program.impls[block].of, ImplOf::Trait { .. }),
            Parent::Module | Parent::Struct(_) | Parent::Body(_) => false,
        };
        // What the block's condition brings, the condition of a function in it may name.
        if let Parent::Impl(block) = parent {
            self.known = self.program.condition_of_impl(block);
        }
        let mut condition = self.known;
        if let Some(when) = when {
            if is_part {
                let at = self.at(when);
                self.error(SemaError::Resolve(ResolveError::WhenOfPart { at }));
                return;
            }
            let stated = self.stated(when, Under::Def(def));
            condition = self.program.conditions.and(condition, stated);
        }
        if kind == DefKind::Fn
            && let Node::Test { kind, .. } = self.node(node)
        {
            let test = self.program.conditions.fact(Fact::Built(kind), true);
            condition = self.program.conditions.and(condition, test);
        }
        if condition != self.known {
            self.program.conditions.set_def(def, condition);
        }
    }

    /// Reports `def`, which every build has, where it stands under a condition.
    fn always(&mut self, def: DefId) {
        if self.program.condition_of(def) != Conditions::ALWAYS {
            let at = self.program.def_location(def);
            self.error(SemaError::Resolve(ResolveError::WhenOfLanguage { at }));
        }
    }

    /// The condition that `@when` states at `node`, whose expression is computed later.
    fn stated(&mut self, node: NodeId, of: Under) -> ConditionId {
        let Node::When { condition } = self.node(node) else {
            unreachable!("a condition's node is its marker");
        };
        self.program.conditions.stated.push(Stated {
            module: self.module,
            node,
            known: self.known,
            of,
        });
        self.implied(condition, true, TestIs::Word, 0)
    }

    /// What is known where the condition at `node` is `holds`, where `depth` bindings lead to it. A
    /// part that names what a body declares says nothing.
    fn implied(&mut self, node: NodeId, holds: bool, test: TestIs, depth: u32) -> ConditionId {
        let fact = match self.node(node) {
            Node::Paren { inner } => return self.implied(inner, holds, test, depth),
            Node::Unary {
                op: UnaryOp::Not,
                operand,
            } => return self.implied(operand, !holds, test, depth),
            Node::Binary {
                op: op @ (BinaryOp::And | BinaryOp::Or),
                lhs,
                rhs,
            } => {
                let lhs = self.implied(lhs, holds, test, depth);
                let rhs = self.implied(rhs, holds, test, depth);
                return if (op == BinaryOp::And) == holds {
                    self.program.conditions.and(lhs, rhs)
                } else {
                    self.program.conditions.or(lhs, rhs)
                };
            }
            Node::Name
                if test == TestIs::Word
                    && let Some(kind) =
                        TestKind::of_word(self.token_text(self.first_token(node))) =>
            {
                Some(Fact::Built(kind))
            }
            Node::Name | Node::Field { .. }
                if let Some(def) = self.declared_at(node)
                    && let Node::ComptimeLet { value, .. } = self.def_node(def)
                    && depth < Self::BINDING_DEPTH_MAX =>
            {
                return self.away(|resolver| {
                    resolver.enter(resolver.program.defs[def].module);
                    resolver.implied(value, holds, TestIs::Name, depth + 1)
                });
            }
            Node::Binary {
                op: op @ (BinaryOp::Eq | BinaryOp::Ne),
                lhs,
                rhs,
            } if let Some(fact) = self
                .asked(lhs, depth)
                .and_then(|asked| self.variant_asked(asked, rhs)) =>
            {
                let holds = (op == BinaryOp::Eq) == holds;
                return self.program.conditions.fact(fact, holds);
            }
            _ => self.expression_asked(node),
        };
        fact.map_or(Conditions::ALWAYS, |fact| {
            self.program.conditions.fact(fact, holds)
        })
    }

    /// How many bindings that name one another are read to tell a condition: past this one, as
    /// where they are in a circle, the binding is what is asked.
    const BINDING_DEPTH_MAX: u32 = 16;

    fn def_node(&self, def: DefId) -> Node {
        let Def { module, node, .. } = self.program.defs[def];
        self.program.asts[self.program.modules[module].file].node(node)
    }

    /// The expression at `node` as what a condition asks: none where it names what a body declares
    /// or a generic parameter, which is another thing elsewhere.
    fn expression_asked(&mut self, node: NodeId) -> Option<Fact> {
        let mut key = String::new();
        self.push_key(node, &mut key).then_some(())?;
        let at = self.at(node);
        let text = self.program.files[at.file].slice(at.span);
        let words: Vec<_> = text.split_whitespace().collect();
        let written = words.join(" ");
        Some(self.program.conditions.asked(&key, written))
    }

    /// Appends the tokens of `node` to `key`, each item as its definition, or stops at a name that
    /// is another thing elsewhere.
    fn push_key(&self, node: NodeId, key: &mut String) -> bool {
        if let Some(def) = self.declared_at(node) {
            key.extend(["#", &def.index().to_string(), " "]);
            return true;
        }
        let ast = &self.program.asts[self.file];
        let (first, last) = ast.token_range(node);
        if ast.node(node) == Node::Name && self.is_of_body(first) {
            return false;
        }
        let mut children = Vec::new();
        ast.children(node, &mut children);
        let mut tokens = ast.tokens().ids().skip(index::to_usize(first.index()));
        for child in children {
            let (start, end) = ast.token_range(child);
            let before = tokens.by_ref().take_while(|&token| token != start);
            before.for_each(|token| self.push_token(token, key));
            if !self.push_key(child, key) {
                return false;
            }
            if end != start {
                tokens.by_ref().find(|&token| token == end);
            }
        }
        let after = tokens.take_while(|&token| token.index() <= last.index());
        after.for_each(|token| self.push_token(token, key));
        true
    }

    /// Whether the name at `token` is what a body declares, or a generic parameter.
    fn is_of_body(&self, token: TokenId) -> bool {
        let name = self.program.symbols.get(self.token_text(token));
        name.is_some_and(|name| self.local(name).is_some() || self.generic_named(name).is_some())
    }

    fn push_token(&self, token: TokenId, key: &mut String) {
        key.extend([self.token_text(token), " "]);
    }

    /// What is known where the condition at `node`, of a `comptime if` here, is `holds`.
    pub(crate) fn known_where(&mut self, node: NodeId, holds: bool) -> ConditionId {
        let implied = self.implied(node, holds, TestIs::Word, 0);
        self.program.conditions.and(self.known, implied)
    }

    /// What is known in each of `arms`, of a `comptime match` of `scrutinees`: that its patterns
    /// match, and that those of no arm before it do.
    pub(crate) fn known_in_arms(
        &mut self,
        scrutinees: NodeList,
        arms: NodeList,
    ) -> Vec<ConditionId> {
        let mut before = self.known;
        let mut known = Vec::new();
        for nth in 0..arms.len() {
            let Node::Arm {
                patterns, guard, ..
            } = self.node(self.nth(arms, nth))
            else {
                unreachable!("a `comptime match` has arms alone");
            };
            let mut taken = before;
            let mut passed = None;
            for nth in 0..patterns.len().min(scrutinees.len()) {
                let asked = self.nth(scrutinees, nth);
                let pattern = self.nth(patterns, nth);
                // It never misses, so another pattern of the arm does.
                if self.node(pattern) == Node::Wildcard {
                    continue;
                }
                let matched = self.implied_by_pattern(asked, pattern, true);
                taken = self.program.conditions.and(taken, matched);
                let missed = self.implied_by_pattern(asked, pattern, false);
                passed = Some(match passed {
                    Some(passed) => self.program.conditions.or(passed, missed),
                    None => missed,
                });
            }
            known.push(taken);
            if let (None, Some(passed)) = (guard, passed) {
                before = self.program.conditions.and(before, passed);
            }
        }
        known
    }

    fn implied_by_pattern(&mut self, asked: NodeId, pattern: NodeId, holds: bool) -> ConditionId {
        match self.node(pattern) {
            Node::Paren { inner } => self.implied_by_pattern(asked, inner, holds),
            Node::Binary {
                op: BinaryOp::BitOr,
                lhs,
                rhs,
            } => {
                let lhs = self.implied_by_pattern(asked, lhs, holds);
                let rhs = self.implied_by_pattern(asked, rhs, holds);
                if holds {
                    self.program.conditions.or(lhs, rhs)
                } else {
                    self.program.conditions.and(lhs, rhs)
                }
            }
            Node::True => self.implied(asked, holds, TestIs::Name, 0),
            Node::False => self.implied(asked, !holds, TestIs::Name, 0),
            _ => {
                let asked = self.asked(asked, 0);
                let fact = asked.and_then(|asked| self.variant_asked(asked, pattern));
                fact.map_or(Conditions::ALWAYS, |fact| {
                    self.program.conditions.fact(fact, holds)
                })
            }
        }
    }

    /// What of the target is asked at `node`, where `depth` bindings lead to it: `target.os`, which
    /// is a `comptime` binding of the library's, or a binding of that. It holds what an intrinsic
    /// gives that the package of the item declares.
    fn asked(&mut self, node: NodeId, depth: u32) -> Option<Asked> {
        if let Node::Call { callee, .. } = self.node(node) {
            let Def { module, name, .. } = self.program.defs[self.declared_at(callee)?];
            let is_of = |item| {
                let def = self.program.lang.get(item);
                let package = |module: ModuleId| self.program.modules[module].package;
                def.is_some_and(|def| package(self.program.defs[def].module) == package(module))
            };
            return match &self.program.symbols[name] {
                "target_os" if is_of(LangItem::Os) => Some(Asked::Os),
                "target_arch" if is_of(LangItem::Arch) => Some(Asked::Arch),
                _ => None,
            };
        }
        let def = self.declared_at(node)?;
        let Node::ComptimeLet { value, .. } = self.def_node(def) else {
            return None;
        };
        if depth == Self::BINDING_DEPTH_MAX {
            return None;
        }
        self.away(|resolver| {
            resolver.enter(resolver.program.defs[def].module);
            resolver.asked(value, depth + 1)
        })
    }

    /// The variant at `node` of what is asked: `Os.Linux`, or `.Linux` in a pattern.
    fn variant_asked(&self, asked: Asked, node: NodeId) -> Option<Fact> {
        let name = match self.node(node) {
            Node::VariantName { name } => name,
            Node::Field { base, name } => {
                let item = match asked {
                    Asked::Arch => LangItem::Arch,
                    Asked::Os => LangItem::Os,
                };
                (self.declared_at(base)? == self.program.lang.get(item)?).then_some(name)?
            }
            _ => return None,
        };
        let name = self.token_text(name);
        match asked {
            Asked::Arch => named(&Arch::ALL, LangItem::Arch, name).map(Fact::Arch),
            Asked::Os => named(&Os::ALL, LangItem::Os, name).map(Fact::Os),
        }
    }

    /// The item that `node` names, by its name or by its module's, where it does. Nothing is
    /// told of it.
    fn declared_at(&self, node: NodeId) -> Option<DefId> {
        let symbol = |token| self.program.symbols.get(self.token_text(token));
        if self.is_of_body(self.first_token(node)) {
            return None;
        }
        match self.node(node) {
            Node::Name => {
                let name = symbol(self.first_token(node))?;
                let module = &self.program.modules[self.module];
                if let Some(&def) = module.items.get(&name) {
                    return Some(def);
                }
                match module.imports.get(&name)?.target {
                    Ok(Entity::Def(def)) => Some(def),
                    Ok(Entity::Module(_)) | Err(Reported(())) => None,
                }
            }
            Node::Field { base, name } => {
                let Node::Name = self.node(base) else {
                    return None;
                };
                let module = self.imported_module(symbol(self.first_token(base))?)?;
                self.program.modules[module]
                    .items
                    .get(&symbol(name)?)
                    .copied()
            }
            _ => None,
        }
    }
}

/// The one of `all`, whose variants `item` declares in their order, that has the name `name`.
fn named<T: Copy>(all: &[T], item: LangItem, name: &str) -> Option<T> {
    let mut variants = item.variants().iter();
    let nth = variants.position(|variant| variant.name == name)?;
    Some(all[nth])
}
