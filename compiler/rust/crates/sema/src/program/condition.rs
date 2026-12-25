//! Where an item is there: what `@when(…)` says, what a branch of a `comptime if` makes known,
//! and whether one holds wherever another does.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem;

use collections::{Id, IndexMap, Interner, StrInterner, index};
use syntax::{NodeId, TestKind};
use target::{Arch, Os};

use crate::program::Program;
use crate::program::comptime_value::{Comptime, ComptimeValue};
use crate::program::def::{DefId, Parent};
use crate::program::impl_block::ImplId;
use crate::program::module::ModuleId;
use crate::value::Value;

pub(crate) type ConditionId = Id<Condition>;

/// A thing a build is or is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Fact {
    /// `test`, or `bench`: those are built.
    Built(TestKind),
    Arch(Arch),
    Os(Os),
    /// Any other `comptime` expression, which is one wherever it is the same.
    Asked(AskedId),
}

/// An expression, by its tokens, each name as the item it is.
pub(crate) type AskedId = Id<str>;

/// A condition, with each `!` at the facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Condition {
    /// What holds in every build.
    Always,
    Fact {
        fact: Fact,
        holds: bool,
    },
    And(ConditionId, ConditionId),
    Or(ConditionId, ConditionId),
}

/// One build, as far as a condition asks.
#[derive(Debug, Clone, Copy)]
struct Build<'a> {
    tests: Option<TestKind>,
    arch: Arch,
    os: Os,
    /// The expressions that are told apart, each of which holds where its bit in `holding` is set.
    asked: &'a [AskedId],
    holding: u32,
}

/// An `@when` that is read: its expression is computed once every type is known.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stated {
    pub(crate) module: ModuleId,
    pub(crate) node: NodeId,
    /// What holds where it is written.
    pub(crate) known: ConditionId,
    pub(crate) of: Under,
}

/// What stands under a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Under {
    /// The whole file of a module.
    Module,
    /// An `impl` block.
    Block,
    Def(DefId),
}

/// The conditions of a program, and what stands under each.
#[derive(Debug)]
pub(crate) struct Conditions {
    rows: Interner<Condition>,
    asked: StrInterner,
    /// How each expression of `asked` was first written.
    written: Vec<String>,
    pub(crate) stated: Vec<Stated>,
    /// Whether the second holds wherever the first does, for each pair asked.
    implied: IndexMap<(ConditionId, ConditionId), bool>,
    /// The condition of each file, block and definition that states one, its file's with it: any
    /// other's is its file's. A `comptime` value of a body has what is known where it stands.
    of_module: IndexMap<ModuleId, ConditionId>,
    of_impl: IndexMap<ImplId, ConditionId>,
    of_def: IndexMap<DefId, ConditionId>,
    /// The files and the definitions whose own condition does not hold in this build.
    absent: Vec<(ModuleId, Under)>,
}

impl Conditions {
    pub(crate) const ALWAYS: ConditionId = Id::new(0);

    /// How many expressions are told apart at most, as each doubles the builds that are tried. A
    /// condition of more is known to hold nowhere but under itself.
    const ASKED_MAX: usize = 16;

    pub(crate) fn new() -> Self {
        let mut rows = Interner::new();
        let always = rows.intern(Condition::Always);
        assert_eq!(always, Self::ALWAYS, "the first condition interned");
        Self {
            rows,
            asked: StrInterner::new(),
            written: Vec::new(),
            stated: Vec::new(),
            implied: IndexMap::default(),
            of_module: IndexMap::default(),
            of_impl: IndexMap::default(),
            of_def: IndexMap::default(),
            absent: Vec::new(),
        }
    }

    pub(crate) fn fact(&mut self, fact: Fact, holds: bool) -> ConditionId {
        self.rows.intern(Condition::Fact { fact, holds })
    }

    /// The fact that the expression of the tokens `key` holds, `written` so.
    pub(crate) fn asked(&mut self, key: &str, written: String) -> Fact {
        let id = self.asked.intern(key);
        if index::to_usize(id.index()) == self.written.len() {
            self.written.push(written);
        }
        Fact::Asked(id)
    }

    pub(crate) fn and(&mut self, a: ConditionId, b: ConditionId) -> ConditionId {
        if self.implies(a, b) {
            a
        } else if self.implies(b, a) {
            b
        } else {
            self.rows.intern(Condition::And(a, b))
        }
    }

    pub(crate) fn or(&mut self, a: ConditionId, b: ConditionId) -> ConditionId {
        if self.implies(a, b) {
            b
        } else if self.implies(b, a) {
            a
        } else {
            self.rows.intern(Condition::Or(a, b))
        }
    }

    /// Whether `needed` holds in each build that `known` does: every one is tried. Where
    /// the two ask too many expressions, one that `known` alone asks is taken to be as each place
    /// of it has it, by which less is known.
    pub(crate) fn implies(&mut self, known: ConditionId, needed: ConditionId) -> bool {
        if needed == Self::ALWAYS || known == needed {
            return true;
        }
        if let Some(&is_implied) = self.implied.get(&(known, needed)) {
            return is_implied;
        }
        let mut asked = Vec::new();
        self.asked_in(needed, &mut asked);
        let needed_count = asked.len();
        self.asked_in(known, &mut asked);
        if asked.len() > Self::ASKED_MAX {
            asked.truncate(needed_count);
        }
        let is_implied = asked.len() <= Self::ASKED_MAX
            && Build::all(&asked)
                .all(|build| !self.holds_in(known, build) || self.holds_in(needed, build));
        self.implied.insert((known, needed), is_implied);
        is_implied
    }

    fn asked_in(&self, condition: ConditionId, out: &mut Vec<AskedId>) {
        match self.rows[condition] {
            Condition::Fact {
                fact: Fact::Asked(asked),
                ..
            } if !out.contains(&asked) => out.push(asked),
            Condition::Always | Condition::Fact { .. } => {}
            Condition::And(a, b) | Condition::Or(a, b) => {
                self.asked_in(a, out);
                self.asked_in(b, out);
            }
        }
    }

    fn holds_in(&self, condition: ConditionId, build: Build<'_>) -> bool {
        match self.rows[condition] {
            Condition::Always => true,
            Condition::Fact { fact, holds } => {
                let is_so = match fact {
                    Fact::Built(kind) => build.tests == Some(kind),
                    Fact::Arch(arch) => build.arch == arch,
                    Fact::Os(os) => build.os == os,
                    Fact::Asked(asked) => match build.asked.iter().position(|&of| of == asked) {
                        Some(nth) => (build.holding >> nth) & 1 == 1,
                        None => return true,
                    },
                };
                is_so == holds
            }
            Condition::And(a, b) => self.holds_in(a, build) && self.holds_in(b, build),
            Condition::Or(a, b) => self.holds_in(a, build) || self.holds_in(b, build),
        }
    }

    /// `condition` as `@when` takes it.
    pub(crate) fn text(&self, condition: ConditionId) -> String {
        match self.rows[condition] {
            Condition::Always => unreachable!("what holds always is asked of nothing"),
            Condition::Fact { fact, holds } => {
                let (asked, variant) = match fact {
                    Fact::Built(kind) => {
                        return format!("{}{}", if holds { "" } else { "!" }, kind.word());
                    }
                    Fact::Arch(arch) => ("arch", format!("Arch.{arch:?}")),
                    Fact::Os(os) => ("os", format!("Os.{os:?}")),
                    Fact::Asked(asked) => {
                        let written = &self.written[index::to_usize(asked.index())];
                        let is_name = written
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'));
                        return match (holds, is_name) {
                            (true, _) => written.clone(),
                            (false, true) => format!("!{written}"),
                            (false, false) => format!("!({written})"),
                        };
                    }
                };
                let operator = if holds { "==" } else { "!=" };
                format!("target.{asked} {operator} {variant}")
            }
            Condition::And(a, b) => {
                let side = |of| match self.rows[of] {
                    Condition::Or(..) => format!("({})", self.text(of)),
                    _ => self.text(of),
                };
                format!("{} && {}", side(a), side(b))
            }
            Condition::Or(a, b) => format!("{} || {}", self.text(a), self.text(b)),
        }
    }

    pub(crate) fn of_module(&self, module: ModuleId) -> ConditionId {
        let stated = self.of_module.get(&module);
        stated.copied().unwrap_or(Self::ALWAYS)
    }

    pub(crate) fn set_module(&mut self, module: ModuleId, condition: ConditionId) {
        self.of_module.insert(module, condition);
    }

    pub(crate) fn set_impl(&mut self, block: ImplId, condition: ConditionId) {
        self.of_impl.insert(block, condition);
    }

    pub(crate) fn set_def(&mut self, def: DefId, condition: ConditionId) {
        self.of_def.insert(def, condition);
    }
}

impl<'a> Build<'a> {
    fn all(asked: &'a [AskedId]) -> impl Iterator<Item = Self> {
        (0..1_u32 << asked.len()).flat_map(move |holding| {
            Os::ALL.into_iter().flat_map(move |os| {
                Arch::ALL.into_iter().flat_map(move |arch| {
                    [None, Some(TestKind::Test), Some(TestKind::Bench)].map(|tests| Self {
                        tests,
                        arch,
                        os,
                        asked,
                        holding,
                    })
                })
            })
        })
    }
}

impl Program {
    /// Computes each `@when`, so one that is wrong is told of.
    pub(crate) fn compute_conditions(&mut self) {
        let name = self.symbols.intern("when");
        for Stated {
            module,
            node,
            known,
            of,
        } in mem::take(&mut self.conditions.stated)
        {
            let def = self.push_computed(module, Parent::Module, name, node);
            self.conditions.set_def(def, known);
            let at = self.node_location(self.modules[module].file, node);
            // What is wrong with it is reported.
            if let Ok(Comptime {
                value: ComptimeValue::Value(value),
                ..
            }) = self.comptime(def, at, &[])
                && self.types.values[value] == Value::Bool(false)
            {
                self.conditions.absent.push((module, of));
            }
        }
    }

    /// Whether the test `def` is there in this build.
    pub(crate) fn is_test_there(&self, def: DefId) -> bool {
        let module = self.defs[def].module;
        let absent = &self.conditions.absent;
        !absent.contains(&(module, Under::Module)) && !absent.contains(&(module, Under::Def(def)))
    }

    pub(crate) fn condition_of_impl(&self, block: ImplId) -> ConditionId {
        let stated = self.conditions.of_impl.get(&block);
        stated.copied().unwrap_or_else(|| {
            let module = self.impls[block].module;
            self.conditions.of_module(module)
        })
    }

    /// Where `def` is there: where the file, the block or the trait it is in is, and its own
    /// condition holds.
    pub(crate) fn condition_of(&mut self, def: DefId) -> ConditionId {
        // A definition made for one instance stands where what it was made of does.
        let def = match self.specialized(def) {
            Some(instance) if !self.conditions.of_def.contains_key(&def) => instance.def,
            _ => def,
        };
        let module = self.defs[def].module;
        let stated = self.conditions.of_def.get(&def);
        let own = stated
            .copied()
            .unwrap_or_else(|| self.conditions.of_module(module));
        let around = match self.defs[def].parent {
            Parent::Module | Parent::Body(_) => return own,
            Parent::Impl(block) => self.condition_of_impl(block),
            Parent::Trait(owner) | Parent::Struct(owner) => self.condition_of(owner),
        };
        self.conditions.and(own, around)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_condition_implies_what_holds_in_each_of_its_builds() {
        let mut all = Conditions::new();
        let test = all.fact(Fact::Built(TestKind::Test), true);
        let shipped = all.fact(Fact::Built(TestKind::Test), false);
        let benched = all.fact(Fact::Built(TestKind::Bench), true);
        let linux = all.fact(Fact::Os(Os::Linux), true);
        let macos = all.fact(Fact::Os(Os::Macos), true);
        let windows = all.fact(Fact::Os(Os::Windows), true);
        let not_windows = all.fact(Fact::Os(Os::Windows), false);
        let arm = all.fact(Fact::Arch(Arch::Aarch64), true);
        let not_x86 = all.fact(Fact::Arch(Arch::X86_64), false);
        let unix = all.or(linux, macos);
        let both = all.and(test, linux);
        let never = all.and(test, shipped);
        let [big, loud] = ["#1 > 8", "#2"].map(|key| all.asked(key, String::from(key)));
        let (is_big, is_small) = (all.fact(big, true), all.fact(big, false));
        let is_loud = all.fact(loud, true);
        let either = all.or(is_big, is_loud);
        let neither_way = all.or(is_big, is_small);
        let quiet_if_big = all.or(is_small, is_loud);
        let split = all.and(is_big, quiet_if_big);
        let mut many = is_big;
        for nth in 0..Conditions::ASKED_MAX {
            let fact = all.asked(&format!("many {nth}"), String::new());
            let fact = all.fact(fact, true);
            many = all.and(many, fact);
        }
        for (known, needed, is_implied) in [
            (Conditions::ALWAYS, Conditions::ALWAYS, true),
            (test, Conditions::ALWAYS, true),
            (Conditions::ALWAYS, test, false),
            (test, shipped, false),
            // A build is of the tests, of the benches or of neither.
            (benched, shipped, true),
            (shipped, benched, false),
            (both, test, true),
            (both, linux, true),
            (test, both, false),
            (linux, unix, true),
            (unix, linux, false),
            // A system is one of the three, and an architecture one of the two.
            (unix, not_windows, true),
            (not_windows, unix, true),
            (arm, not_x86, true),
            (not_x86, arm, true),
            (windows, not_windows, false),
            (windows, arm, false),
            (is_big, is_big, true),
            (is_big, is_small, false),
            (is_big, is_loud, false),
            (is_big, either, true),
            (either, is_big, false),
            (Conditions::ALWAYS, is_big, false),
            (Conditions::ALWAYS, neither_way, true),
            // What no build is has everything.
            (never, windows, true),
            // Either way of the one leaves the other.
            (split, is_loud, true),
            // One asks of more expressions than are told apart: what the other asks is.
            (many, is_big, true),
            (is_big, many, false),
            (many, many, true),
        ] {
            let (from, to) = (all.rows[known], all.rows[needed]);
            assert_eq!(all.implies(known, needed), is_implied, "{from:?} {to:?}");
            assert_eq!(all.implies(known, needed), is_implied, "asked again");
        }
    }

    #[test]
    fn a_condition_is_written_as_it_is_taken() {
        let mut all = Conditions::new();
        let test = all.fact(Fact::Built(TestKind::Test), true);
        let shipped = all.fact(Fact::Built(TestKind::Test), false);
        let linux = all.fact(Fact::Os(Os::Linux), true);
        let not_arm = all.fact(Fact::Arch(Arch::Aarch64), false);
        let either = all.or(shipped, linux);
        let all_of = all.and(either, not_arm);
        let last = all.or(all_of, test);
        let big = all.asked("#1 > 8", String::from("ROWS > 8"));
        // Written another way elsewhere, it is the same.
        assert_eq!(all.asked("#1 > 8", String::from("map.ROWS > 8")), big);
        let audio = all.asked("#2", String::from("options.audio"));
        let (is_small, is_mute) = (all.fact(big, false), all.fact(audio, false));
        assert_eq!(all.text(is_small), "!(ROWS > 8)");
        assert_eq!(all.text(is_mute), "!options.audio");
        assert_eq!(
            all.text(last),
            "(!test || target.os == Os.Linux) && target.arch != Arch.Aarch64 || test"
        );
        // One that holds wherever the other does adds nothing, or is all there is.
        assert_eq!(all.and(linux, either), linux);
        assert_eq!(all.or(linux, either), either);
        assert_eq!(all.and(Conditions::ALWAYS, test), test);
        assert_eq!(all.and(test, test), test);
        assert_eq!(all.or(test, Conditions::ALWAYS), Conditions::ALWAYS);
        assert_eq!(all.or(test, test), test);
    }
}
