use alloc::vec::Vec;

use hype_sema::{Program, Repr, Scalar, TyId};
use hype_syntax::FloatType;

/// How the arguments of one call travel: the first integers and pointers in the registers of
/// their kind, the first floats in those of theirs, and the rest on the stack, from the
/// caller's stack pointer upwards. A pair takes two integer registers one after the other, or
/// where they are not left, two slots of the stack and no integer register after it, as
/// AAPCS64 passes a composite of two words. A struct travels as a pointer to a copy the
/// caller makes in its own frame, which the callee may write to.
/// Assigned anew for each call and each function, into the same buffer.
#[derive(Debug, Default)]
pub(crate) struct Arguments {
    args: Vec<Arg>,
    stack_size: u64,
    copies_size: u64,
}

/// How a function is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Convention<R: 'static> {
    /// What passes the integers and pointers, in order.
    pub(crate) integers: &'static [R],
    /// How many floats are passed in registers, from the first.
    pub(crate) float_count: u8,
    pub(crate) registers: Registers,
    pub(crate) stack: StackSlots,
    /// The bytes the caller leaves free above its stack pointer for the callee, below the
    /// arguments on the stack.
    pub(crate) shadow_size: u64,
}

/// Which register of its kind an argument takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Registers {
    /// The next one of the kind.
    ByKind,
    /// The one of its position among all arguments, whatever kinds those before it are of.
    ByPosition,
}

/// The bytes of the stack an argument takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StackSlots {
    /// 8 each.
    Words,
    /// Its own size, aligned to it.
    Packed,
}

/// How one argument travels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arg {
    /// A value of no bytes is not passed.
    None,
    Scalar(Scalar, ArgLoc),
    /// Each of the two scalars, where it travels.
    Pair([(Scalar, ArgLoc); 2]),
    Copied {
        /// Where the copy starts in the caller's copies.
        copy_at: u64,
        size: u64,
        pointer: ArgLoc,
    },
    /// An argument past a variadic function's parameters, a number or a raw pointer: in the
    /// register an integer would be in, a float in that of its kind too, or on the stack.
    Variadic(ArgLoc),
}

/// Where a value of at most 8 bytes travels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArgLoc {
    /// In the register of this number among those that pass integers and pointers.
    Integer(u8),
    /// In the register of this number among those that pass floats.
    Float(u8, FloatType),
    /// At this many bytes above the caller's stack pointer.
    Stack(u64),
}

impl Arguments {
    /// The bytes of the stack one argument takes.
    const STACK_SLOT: u64 = 8;

    /// Assigns the arguments of a call of a function that takes `params`, by the rule of
    /// `convention`, and `variadic` arguments past them. Those take 8 bytes each of the stack
    /// after the parameters', as [Apple's rule](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms#Update-code-that-passes-arguments-to-variadic-functions)
    /// passes them, or the registers left first where those go by position, as
    /// [Microsoft's](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention#varargs)
    /// does: a variadic function is one of the system's library, so of one of the two.
    pub(crate) fn assign<R>(
        &mut self,
        program: &Program,
        params: &[TyId],
        convention: &Convention<R>,
        variadic: u32,
    ) {
        let integer_count = u8::try_from(convention.integers.len()).expect("a few registers");
        self.args.clear();
        self.stack_size = convention.shadow_size;
        self.copies_size = 0;
        // The next register of each kind: past the last, the kind goes to the stack for
        // good.
        let (mut gp, mut fp) = (0, 0);
        for &param in params {
            let repr = program.repr(param);
            if let Repr::Pair(first, second) = repr {
                assert!(
                    ![first, second]
                        .iter()
                        .any(|scalar| matches!(scalar, Scalar::Float(_))),
                    "a pair is of integers and addresses"
                );
                let locs = if gp + 2 <= integer_count {
                    gp += 2;
                    [ArgLoc::Integer(gp - 2), ArgLoc::Integer(gp - 1)]
                } else {
                    gp = integer_count;
                    let at = self.stack_size;
                    self.stack_size = at.saturating_add(2 * Self::STACK_SLOT);
                    [
                        ArgLoc::Stack(at),
                        ArgLoc::Stack(at.saturating_add(Self::STACK_SLOT)),
                    ]
                };
                self.args
                    .push(Arg::Pair([(first, locs[0]), (second, locs[1])]));
                continue;
            }
            let float = match repr {
                Repr::Scalar(Scalar::Float(ty)) => Some(ty),
                Repr::Scalar(_) | Repr::Aggregate => None,
                Repr::Pair(..) => unreachable!("a pair is passed above"),
            };
            let (next, count) = if float.is_some() {
                (&mut fp, convention.float_count)
            } else {
                (&mut gp, integer_count)
            };
            let mut loc = || {
                if *next < count {
                    *next += 1;
                    match float {
                        Some(ty) => ArgLoc::Float(*next - 1, ty),
                        None => ArgLoc::Integer(*next - 1),
                    }
                } else {
                    let size = match (convention.stack, repr) {
                        (StackSlots::Packed, Repr::Scalar(scalar)) => scalar.size(),
                        _ => Self::STACK_SLOT,
                    };
                    // The sizes are held to a frame's bound by the frame, and saturate until
                    // then.
                    let at = self.stack_size.checked_next_multiple_of(size);
                    let at = at.unwrap_or(u64::MAX);
                    self.stack_size = at.saturating_add(size);
                    ArgLoc::Stack(at)
                }
            };
            self.args.push(match repr {
                Repr::Scalar(Scalar::Unit) => Arg::None,
                Repr::Scalar(scalar) => Arg::Scalar(scalar, loc()),
                Repr::Pair(..) => unreachable!("a pair is passed above"),
                Repr::Aggregate => {
                    let pointer = loc();
                    let layout = program.layout(param);
                    let layout = layout.expect("a type of a checked body has its layout");
                    let copy_at = self.copies_size.checked_next_multiple_of(layout.align);
                    let copy_at = copy_at.unwrap_or(u64::MAX);
                    self.copies_size = copy_at.saturating_add(layout.size);
                    Arg::Copied {
                        copy_at,
                        size: layout.size,
                        pointer,
                    }
                }
            });
            if convention.registers == Registers::ByPosition {
                gp = gp.max(fp);
                fp = gp;
            }
        }
        for _ in 0..variadic {
            let loc = if convention.registers == Registers::ByPosition && gp < integer_count {
                gp += 1;
                ArgLoc::Integer(gp - 1)
            } else {
                let at = self.stack_size.checked_next_multiple_of(Self::STACK_SLOT);
                let at = at.unwrap_or(u64::MAX);
                self.stack_size = at.saturating_add(Self::STACK_SLOT);
                ArgLoc::Stack(at)
            };
            self.args.push(Arg::Variadic(loc));
        }
    }

    /// The arguments, in their order.
    pub(crate) fn args(&self) -> &[Arg] {
        &self.args
    }

    /// The bytes of the stack the arguments take.
    pub(crate) const fn stack_size(&self) -> u64 {
        self.stack_size
    }

    /// The bytes the copies of the structs take.
    pub(crate) const fn copies_size(&self) -> u64 {
        self.copies_size
    }
}

#[cfg(test)]
mod tests {
    use hype_syntax::IntType;

    use super::*;
    use crate::fixture;

    const WORDS: Convention<()> = Convention {
        integers: &[(); 8],
        float_count: 8,
        registers: Registers::ByKind,
        stack: StackSlots::Words,
        shadow_size: 0,
    };
    const PACKED: Convention<()> = Convention {
        stack: StackSlots::Packed,
        ..WORDS
    };
    const POSITIONS: Convention<()> = Convention {
        integers: &[(); 4],
        float_count: 4,
        registers: Registers::ByPosition,
        shadow_size: 32,
        ..WORDS
    };

    #[test]
    fn each_kind_fills_its_eight_registers_then_the_stack() {
        let (program, _) = fixture::program(
            "struct Pair { x: i64, y: i64 }
struct Odd { a: u8, b: u8, c: u8 }
fn mixed(
    a: i64, x: f64, unit: (), b: bool, pair: Pair, c: u8, d: i64, e: i64, f: i64, g: i64,
    ninth: i64, y: f32, odd: Odd, tenth: u16,
    f2: f64, f3: f64, f4: f64, f5: f64, f6: f64, f7: f64, ninth_float: f64, tenth_float: f32,
) { }
fn none() { }
fn positions(a: i64, x: f64, b: u8, y: f64, c: i32, z: f64) { }
fn two(x: f64, a: i64) { }
fn texts(a: &Str, n1: i64, n2: i64, n3: i64, n4: i64, b: &Str, c: &Str, n5: i64) { }
fn split(n1: i64, n2: i64, n3: i64, n4: i64, n5: i64, n6: i64, n7: i64, a: &Str, n8: i64) { }
fn packed(
    n1: i64, n2: i64, n3: i64, n4: i64, n5: i64, n6: i64, n7: i64, n8: i64,
    a: i32, b: u8, c: i64, d: u16,
) { }
fn main() { }",
        );
        let params = |name: &str| {
            let mut bodies = program.bodies();
            let (def, _) = bodies
                .find(|&(instance, _)| program.name(program.instance(instance).def) == name)
                .unwrap();
            program.signature_types(def).0
        };
        let mut arguments = Arguments::default();
        arguments.assign(&program, params("mixed"), &WORDS, 0);

        let scalar = |arg: Arg| match arg {
            Arg::Scalar(_, loc) => loc,
            other => panic!("{other:?}"),
        };
        let gp = |n| ArgLoc::Integer(n);
        let fp = |n| ArgLoc::Float(n, FloatType::F64);
        let args = arguments.args();
        assert_eq!(args.len(), 22);
        assert_eq!(scalar(args[0]), gp(0));
        assert_eq!(scalar(args[1]), fp(0));
        assert_eq!(scalar(args[11]), ArgLoc::Float(1, FloatType::F32));
        assert_eq!(args[2], Arg::None);
        assert_eq!(args[3], Arg::Scalar(Scalar::Bool, gp(1)));
        // A struct is its address, an integer register like any other, and a copy.
        let pair = Arg::Copied {
            copy_at: 0,
            size: 16,
            pointer: gp(2),
        };
        assert_eq!(args[4], pair);
        for (nth, reg) in (5..10).zip(3..8) {
            assert_eq!(scalar(args[nth]), gp(reg), "{nth}");
        }
        // The ninth integer and what follows it go to the stack, 8 bytes each, while the
        // floats still have registers.
        assert_eq!(scalar(args[10]), ArgLoc::Stack(0));
        assert!(matches!(
            args[11],
            Arg::Scalar(Scalar::Float(FloatType::F32), _)
        ));
        let odd = Arg::Copied {
            copy_at: 16,
            size: 3,
            pointer: ArgLoc::Stack(8),
        };
        assert_eq!(args[12], odd);
        assert!(matches!(
            args[13],
            Arg::Scalar(Scalar::Int(IntType::Bits { .. }), ArgLoc::Stack(16))
        ));
        for (nth, reg) in (14..21).zip(2..8) {
            assert_eq!(scalar(args[nth]), fp(reg), "{nth}");
        }
        // The ninth float and the tenth join them there.
        assert_eq!(scalar(args[20]), ArgLoc::Stack(24));
        assert_eq!(scalar(args[21]), ArgLoc::Stack(32));
        assert_eq!(arguments.stack_size(), 40);
        assert_eq!(arguments.copies_size(), 19);

        // Five structs of 2^62 bytes are more than is counted, and the count stays there.
        let (huge, _) = fixture::huge();
        let mut bodies = huge.bodies();
        let (five, _) = bodies
            .find(|&(instance, _)| huge.name(huge.instance(instance).def) == "five")
            .unwrap();
        arguments.assign(&huge, huge.signature_types(five).0, &WORDS, 0);
        let copy_at = |nth: usize| match arguments.args()[nth] {
            Arg::Copied { copy_at, size, .. } => (copy_at, size),
            other => panic!("{other:?}"),
        };
        assert_eq!(copy_at(0), (0, 1 << 62));
        assert_eq!(copy_at(3), (3 << 62, 1 << 62));
        assert_eq!(copy_at(4), (u64::MAX, 1 << 62));
        assert_eq!(arguments.copies_size(), u64::MAX);

        // A pair takes two registers, the last two too, and past them two slots.
        let text = |locs: [ArgLoc; 2]| {
            let (address, len) = (Scalar::Pointer, Scalar::Int(IntType::Usize));
            Arg::Pair([(address, locs[0]), (len, locs[1])])
        };
        arguments.assign(&program, params("texts"), &WORDS, 0);
        let args = arguments.args();
        assert_eq!(args[0], text([gp(0), gp(1)]));
        for (nth, reg) in (1..5).zip(2..6) {
            assert_eq!(scalar(args[nth]), gp(reg), "{nth}");
        }
        assert_eq!(args[5], text([gp(6), gp(7)]));
        assert_eq!(args[6], text([ArgLoc::Stack(0), ArgLoc::Stack(8)]));
        assert_eq!(scalar(args[7]), ArgLoc::Stack(16));
        assert_eq!(arguments.stack_size(), 24);
        // Where one register is left, the pair goes to the stack, and so does every integer
        // after it: `x7` is passed over.
        arguments.assign(&program, params("split"), &WORDS, 0);
        let args = arguments.args();
        assert_eq!(scalar(args[6]), gp(6));
        assert_eq!(args[7], text([ArgLoc::Stack(0), ArgLoc::Stack(8)]));
        assert_eq!(scalar(args[8]), ArgLoc::Stack(16));
        assert_eq!(arguments.stack_size(), 24);

        // Past the registers, 8 bytes an argument in words, and packed each at its
        // size and aligned to it: the `i32` at 0, the `u8` at 4, the `i64` at 8 and the `u16`
        // at 16, 18 bytes.
        let stack = |arguments: &Arguments| -> Vec<ArgLoc> {
            arguments.args()[8..]
                .iter()
                .map(|&arg| scalar(arg))
                .collect()
        };
        arguments.assign(&program, params("packed"), &WORDS, 0);
        let slots = [0, 8, 16, 24].map(ArgLoc::Stack);
        assert_eq!(stack(&arguments), slots);
        assert_eq!(arguments.stack_size(), 32);
        arguments.assign(&program, params("packed"), &PACKED, 0);
        assert_eq!(stack(&arguments), [0, 4, 8, 16].map(ArgLoc::Stack));
        assert_eq!(arguments.stack_size(), 18);
        // Two arguments past them take 8 bytes each from the next multiple of 8: 24 and 32,
        // to 40 bytes.
        arguments.assign(&program, params("packed"), &PACKED, 2);
        assert_eq!(
            arguments.args()[12..],
            [24, 32].map(|at| Arg::Variadic(ArgLoc::Stack(at)))
        );
        assert_eq!(arguments.stack_size(), 40);
        // With none on the stack before them, from its start.
        arguments.assign(&program, params("none"), &PACKED, 1);
        assert_eq!(arguments.args(), [Arg::Variadic(ArgLoc::Stack(0))]);
        assert_eq!(arguments.stack_size(), 8);

        // By position, an argument takes the register of its place and none of the other kind
        // is left for the next. The rest are above the 32 bytes the callee is left.
        arguments.assign(&program, params("positions"), &POSITIONS, 1);
        let args = arguments.args();
        let expected = [
            gp(0),
            fp(1),
            gp(2),
            fp(3),
            ArgLoc::Stack(32),
            ArgLoc::Stack(40),
        ];
        for (nth, loc) in expected.into_iter().enumerate() {
            assert_eq!(scalar(args[nth]), loc, "{nth}");
        }
        assert_eq!(args[6], Arg::Variadic(ArgLoc::Stack(48)));
        assert_eq!(arguments.stack_size(), 56);
        // The arguments past the parameters take the registers left.
        arguments.assign(&program, params("two"), &POSITIONS, 3);
        let past = [gp(2), gp(3), ArgLoc::Stack(32)].map(Arg::Variadic);
        assert_eq!(arguments.args()[2..], past);
        assert_eq!(arguments.stack_size(), 40);
        // The 32 bytes are there for a call that passes nothing.
        arguments.assign(&program, params("none"), &POSITIONS, 0);
        assert_eq!(arguments.stack_size(), 32);

        // The buffer is filled anew.
        arguments.assign(&program, params("none"), &WORDS, 0);
        assert_eq!(arguments.args(), []);
        assert_eq!(arguments.stack_size(), 0);
        assert_eq!(arguments.copies_size(), 0);
    }
}
