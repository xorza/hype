//! The members of a derived struct, one with a `comptime if` or a `comptime for` in its body: as
//! they are declared, and as the fields of one type of it.

use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use collections::index;
use syntax::{Node, NodeId, NodeList};

use crate::program::adt_region::DeclaredRegion;
use crate::program::audience::Audience;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::trait_error::TraitError;
use crate::program::field::Field;
use crate::program::package::Symbol;
use crate::program::reflected::{FieldsIn, Reflected};
use crate::program::reported::Reported;
use crate::program::shape::ShapeRegions;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::resolve::reflection::Turns;
use crate::resolve::{Local, Resolver};

/// What reading the fields of one type of a derived struct holds.
struct Reading {
    /// The type, and the definition that gets its fields.
    ty: TyId,
    shape: DefId,
    turn_count: u32,
    regions: ShapeRegions,
    /// The name of each `comptime for` around the member being read, the innermost last, with
    /// the regions of the field it stands for, by their positions among the type's.
    around: Vec<(Symbol, Vec<u32>)>,
}

impl Resolver<'_> {
    /// Reads the members of the derived struct `def` as they are declared, whatever its
    /// arguments: those of every branch, and of a loop once.
    pub(super) fn declared_members(
        &mut self,
        def: DefId,
        members: NodeList,
    ) -> Result<(), Reported> {
        self.each_member(members, |resolver, member| {
            resolver.declared_member(def, member)
        })
    }

    fn declared_member(&mut self, def: DefId, member: NodeId) -> Result<(), Reported> {
        match self.node(member) {
            Node::FieldDecl {
                attributes,
                visibility,
                name,
                ty,
                ..
            } => {
                self.member_markers(def, member, attributes)?;
                let first = self.first_token(name);
                match self.node(name) {
                    Node::Name => self.declarable(first)?,
                    Node::Field { .. } => {}
                    _ => {
                        let at = self.at(name);
                        return Err(self.error(SemaError::Trait(TraitError::DerivedName { at })));
                    }
                }
                let seen = self.member_audience(def, visibility);
                let ty = self.stored_ty(ty, seen)?;
                let name = self.symbol(first);
                self.fields.push(Field {
                    name,
                    ty,
                    visibility,
                    node: member,
                });
                Ok(())
            }
            Node::Members { members } => self.declared_members(def, members),
            Node::Comptime { inner } => self.declared_member(def, inner),
            Node::If {
                condition,
                then,
                otherwise,
            } => {
                let around = self.known;
                self.known = self.known_where(condition, true);
                let then = self.declared_member(def, then);
                self.known = around;
                self.known = self.known_where(condition, false);
                let otherwise = otherwise.map_or(Ok(()), |node| self.declared_member(def, node));
                self.known = around;
                then.and(otherwise)
            }
            Node::For {
                pattern,
                iterable,
                body,
            } => {
                let Turns { name, first, .. } = self.turns(pattern, iterable, &mut 0)?;
                let scope = self.locals_mark();
                self.declare_local(name, Local::Reflected(first));
                let read = self.declared_member(def, body);
                self.leave(scope);
                read
            }
            node => unreachable!("{node:?} is no member of a struct"),
        }
    }

    /// Reads the fields of `ty`, a type of a derived struct with every argument known, for the
    /// definition `shape`: a run of the program's, and the regions of each.
    pub(crate) fn shape(
        &mut self,
        ty: TyId,
        shape: DefId,
    ) -> Result<(Range<u32>, ShapeRegions), Reported> {
        let TyKind::Adt { def, args } = self.program.types[ty] else {
            unreachable!("a derived struct is a struct");
        };
        self.enter_adt(def);
        self.instance_args = Some(args);
        let Node::Struct { members, .. } = self.node(self.program.defs[def].node) else {
            unreachable!("a struct's node is its declaration");
        };
        let mut reading = Reading {
            ty,
            shape,
            turn_count: 0,
            regions: ShapeRegions::default(),
            around: Vec::new(),
        };
        self.each_member(members, |resolver, member| {
            resolver.read_member(&mut reading, member)
        })?;
        let start = index::from_usize(self.program.fields.len());
        self.program.fields.append(&mut self.fields);
        let end = index::from_usize(self.program.fields.len());
        Ok((start..end, reading.regions))
    }

    fn read_member(&mut self, reading: &mut Reading, member: NodeId) -> Result<(), Reported> {
        match self.node(member) {
            Node::FieldDecl { .. } => self.derived_field(reading, member),
            Node::Members { members } => self.each_member(members, |resolver, member| {
                resolver.read_member(reading, member)
            }),
            Node::Comptime { inner } => match self.node(inner) {
                Node::If { .. } => self.member_if(reading, inner, member),
                _ => self.read_member(reading, inner),
            },
            // After an `else`.
            Node::If { .. } => self.member_if(reading, member, member),
            Node::For {
                pattern,
                iterable,
                body,
            } => {
                let turns = self.turns(pattern, iterable, &mut reading.turn_count)?;
                let Turns { name, first, count } = turns;
                let mut result = Ok(());
                for turn in 0..count {
                    let reflected = first.at_turn(turn);
                    let regions = match reflected {
                        Reflected::Field { of, nth } => {
                            let whole = self.regions_of(reading, iterable);
                            let part = self.field_type(of, nth);
                            let (ty, position) = match of {
                                FieldsIn::Type(ty) => (ty, nth),
                                FieldsIn::Variant { of, nth: variant } => {
                                    (of, self.program.variant_field_index(of, variant, nth))
                                }
                            };
                            let mut regions = Vec::new();
                            self.program.field_regions(ty, position, part, &mut |nth| {
                                regions.push(whole[index::to_usize(nth)]);
                            });
                            regions
                        }
                        // Its fields hold what the enum does.
                        _ => self.regions_of(reading, iterable),
                    };
                    let scope = self.locals_mark();
                    self.declare_local(name, Local::Reflected(reflected));
                    reading.around.push((name, regions));
                    result = self.read_member(reading, body).and(result);
                    reading.around.pop();
                    self.leave(scope);
                }
                result
            }
            node => unreachable!("{node:?} is no member of a struct"),
        }
    }

    /// The members of the branch that `branches`, an `if`, picks. `node` is what its condition
    /// is declared as: the `comptime` before it, where there is one.
    fn member_if(
        &mut self,
        reading: &mut Reading,
        branches: NodeId,
        node: NodeId,
    ) -> Result<(), Reported> {
        let Node::If {
            condition,
            then,
            otherwise,
        } = self.node(branches)
        else {
            unreachable!("matched by both callers");
        };
        let keyword = self.symbol(self.first_token(node));
        let def = self
            .program
            .push_comptime(reading.shape, keyword, node, self.known);
        let mut scope = Vec::new();
        self.outer_scope(&mut scope);
        let holds = self.holds(def, condition, &scope)?;
        let around = self.known;
        self.known = self.known_where(condition, holds);
        let picked = if holds { Some(then) } else { otherwise };
        let read = picked.map_or(Ok(()), |node| self.read_member(reading, node));
        self.known = around;
        read
    }

    /// Adds the field declared at `member`, for the arguments of the type being read.
    fn derived_field(&mut self, reading: &mut Reading, member: NodeId) -> Result<(), Reported> {
        let Node::FieldDecl {
            visibility,
            name,
            ty: written,
            ..
        } = self.node(member)
        else {
            unreachable!("matched by the caller");
        };
        let at = self.at(name);
        let symbol = self.written_name(name)?;
        let position = index::from_usize(self.fields.len());
        let shape = reading.shape;
        if let Some(&first) = self.program.field_indices.get(&(shape, symbol)) {
            let first = self.fields[index::to_usize(first)];
            let first = self.program.field_location(shape, &first);
            return Err(self.error(SemaError::Trait(TraitError::DerivedTwice {
                name: symbol,
                at,
                first,
            })));
        }
        // Who sees the type is told where the member is declared.
        let ty = self.stored_ty(written, Audience::Module)?;
        if self.program.types[ty] == TyKind::Error {
            return Err(Reported(()));
        }
        self.program.field_indices.insert((shape, symbol), position);
        self.fields.push(Field {
            name: symbol,
            ty,
            visibility,
            node: member,
        });
        self.member_regions(reading, written, ty);
        let end = index::from_usize(reading.regions.positions.len());
        reading.regions.of_field.push(end);
        Ok(())
    }

    /// The name written at `node` in a `comptime` block of fields: a plain one, or the `name` of
    /// what a loop goes through.
    pub(crate) fn written_name(&mut self, node: NodeId) -> Result<Symbol, Reported> {
        if self.node(node) == Node::Name {
            return Ok(self.symbol(self.first_token(node)));
        }
        match self.reflected(node) {
            Some(Ok(Reflected::Text(text))) => Ok(text),
            Some(Err(reported)) => Err(reported),
            Some(Ok(_)) | None => {
                let at = self.at(node);
                Err(self.error(SemaError::Trait(TraitError::DerivedName { at })))
            }
        }
    }

    /// Adds the regions of a field of the type `ty`, written at `node`: the type is read again
    /// as the struct declares it, where what a `comptime for` gives stands for itself, and tells
    /// which of the regions are the struct's own, an argument's, or a field's of one.
    fn member_regions(&mut self, reading: &mut Reading, node: NodeId, ty: TyId) {
        if self.program.region_count(ty) == 0 {
            return;
        }
        let args = self.instance_args.take();
        self.given = Some(Vec::new());
        let declared = self.ty(node, Audience::Module);
        let given = self.given.take().expect("set above");
        self.instance_args = args;
        let given: Vec<Vec<u32>> = given
            .into_iter()
            .map(|node| self.regions_of(reading, node))
            .collect();
        let own = self.generic_scope.len();
        let mut positions = mem::take(&mut reading.regions.positions);
        let program = &*self.program;
        program.declared_regions(declared, ty, &mut |region, count| match region {
            DeclaredRegion::Written { .. } => (0..count).for_each(|_| positions.push(0)),
            DeclaredRegion::Param(param) => {
                if let Some(nth) = index::to_usize(param).checked_sub(own) {
                    debug_assert_eq!(given[nth].len(), index::to_usize(count));
                    positions.extend_from_slice(&given[nth]);
                } else {
                    let start = program.arg_regions(reading.ty, param);
                    positions.extend(start..start + count);
                }
            }
            DeclaredRegion::Assoc { .. } | DeclaredRegion::Inferred => {
                unreachable!("a struct's parameter has no bound, so no associated type")
            }
        });
        reading.regions.positions = positions;
    }

    /// The regions of the type that `node`, as `T`, `f.type`, `T.fields` or `f.type.fields`,
    /// names or asks something of, by their positions among those of the type being read.
    fn regions_of(&mut self, reading: &Reading, node: NodeId) -> Vec<u32> {
        let mut root = node;
        while let Node::Field { base: inner, .. } | Node::Paren { inner } = self.node(root) {
            root = inner;
        }
        let name = self.symbol(self.first_token(root));
        if let Some((_, regions)) = reading.around.iter().rev().find(|(of, _)| *of == name) {
            return regions.clone();
        }
        let Some((nth, _)) = self.generic_named(name) else {
            unreachable!("what is reflected starts at a parameter or a loop's name");
        };
        let TyKind::Adt { args, .. } = self.program.types[reading.ty] else {
            unreachable!("a derived struct is a struct");
        };
        let count = match self.program.types.args[args][index::to_usize(nth)] {
            Arg::Ty(arg) => self.program.region_count(arg),
            Arg::Value(_) => 0,
        };
        let start = self.program.arg_regions(reading.ty, nth);
        (start..start + count).collect()
    }
}
