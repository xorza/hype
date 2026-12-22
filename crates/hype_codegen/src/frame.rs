use alloc::vec::Vec;

use hype_collections::index;
use hype_sema::{Callee, LocalId, Mir, Program, Repr, Terminator};

use crate::arguments::{Arguments, Convention};

/// Where a function keeps everything it holds between its first instruction and its last:
/// every local in a slot of its own, with no register kept across two statements. From the
/// stack pointer upwards: the arguments its calls pass on the stack, the copies of the
/// structs they pass, the locals in their order, and where the result goes for one returned
/// in memory. The caller's frame pointer and the address to return to stand above them.
#[derive(Debug, Default)]
pub(crate) struct Frame {
    /// By local.
    homes: Vec<Home>,
    copies: u32,
    result: Option<u32>,
    size: u32,
}

/// Where a local is, in bytes above the stack pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Home {
    /// The value itself is there.
    Direct(u32),
    /// A pointer to the value is there: a struct that is a parameter, in its caller's copy.
    Indirect(u32),
}

/// A function whose locals are past the bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FrameTooLarge;

impl Frame {
    /// The bytes the caller's frame pointer and the address to return to take.
    pub(crate) const RECORD_SIZE: u32 = 16;
    /// The most bytes a frame holds below the caller's frame pointer: what leaves every
    /// offset in a frame, and to an argument above it, below 2^24, which two `add`s of
    /// aarch64 reach. The whole stack of a Linux program is half of it.
    pub(crate) const SIZE_MAX: u32 = (1 << 24) - 2 * Self::RECORD_SIZE;
    /// What the stack pointer is a multiple of.
    const ALIGN: u64 = 16;
    const POINTER_SIZE: u64 = 8;

    /// Lays out the frame of a function. `arguments` is a buffer, `hype` how a function of Hype
    /// is called, and `external` how one of the system's library is, where the program links it.
    pub(crate) fn lay_out<R: Copy>(
        &mut self,
        program: &Program,
        mir: &Mir,
        arguments: &mut Arguments,
        hype: Convention<R>,
        external: Option<Convention<R>>,
    ) -> Result<(), FrameTooLarge> {
        self.homes.clear();
        // The most any one call takes, as a call's are free again when it returns.
        let (mut stack_size, mut copies_size) = (0, 0);
        for block in &mir.blocks {
            let Terminator::Call { callee, args, .. } = block.terminator else {
                continue;
            };
            let (params, convention) = match callee {
                // Where nothing is linked, the call is refused as it is written.
                Callee::Instance(callee) if program.is_extern(callee) => {
                    let params = program.signature_types(callee).0;
                    (params, external.unwrap_or(hype))
                }
                Callee::Instance(callee) => (program.signature_types(callee).0, hype),
                Callee::Virtual { params, .. } => (program.ty_list(params), hype),
                Callee::Item { .. } | Callee::Fn(_) => {
                    unreachable!("a call of a body that runs is of its instance")
                }
            };
            let variadic = mir.operands(args).len() - params.len();
            let variadic = index::from_usize(variadic);
            arguments.assign(program, params, &convention, variadic);
            stack_size = stack_size.max(arguments.stack_size());
            copies_size = copies_size.max(arguments.copies_size());
        }

        // Every sum saturates and is held to the bound at the end: a size is under 2^63.
        let mut end = stack_size.next_multiple_of(Self::ALIGN);
        let mut slot = |size: u64, align: u64| {
            assert!(
                align <= Self::ALIGN,
                "no type aligns past the stack pointer"
            );
            let at = end.checked_next_multiple_of(align).unwrap_or(u64::MAX);
            end = at.saturating_add(size);
            // A slot past the bound is of a frame that is refused.
            u32::try_from(at).unwrap_or(u32::MAX)
        };
        self.copies = slot(copies_size, Self::ALIGN);
        for (local, id) in mir.locals.iter().zip(mir.locals.ids()) {
            let is_param = (1..=mir.param_count).contains(&id.index());
            self.homes.push(match program.repr(local.ty) {
                Repr::Aggregate if is_param => {
                    Home::Indirect(slot(Self::POINTER_SIZE, Self::POINTER_SIZE))
                }
                Repr::Aggregate | Repr::Pair(..) | Repr::Scalar(_) => {
                    let layout = program.layout(local.ty);
                    let layout = layout.expect("a type of a checked body has its layout");
                    Home::Direct(slot(layout.size, layout.align))
                }
            });
        }
        let returns_in_memory = program.repr(mir.locals[Mir::RESULT].ty) == Repr::Aggregate;
        self.result = returns_in_memory.then(|| slot(Self::POINTER_SIZE, Self::POINTER_SIZE));

        self.size = Self::bounded(end)?;
        Ok(())
    }

    /// The size of a frame whose last slot ends at `end`, held to the bound.
    fn bounded(end: u64) -> Result<u32, FrameTooLarge> {
        let size = end.saturating_add(Self::ALIGN - 1) / Self::ALIGN * Self::ALIGN;
        let size = u32::try_from(size).ok();
        size.filter(|&size| size <= Self::SIZE_MAX)
            .ok_or(FrameTooLarge)
    }

    pub(crate) fn home(&self, local: LocalId) -> Home {
        self.homes[index::to_usize(local.index())]
    }

    /// Where the copies of the structs a call passes start.
    pub(crate) const fn copies(&self) -> u32 {
        self.copies
    }

    /// Where the address the result is returned to is kept, for a result that is a struct.
    pub(crate) const fn result(&self) -> Option<u32> {
        self.result
    }

    /// The bytes of the frame below the caller's frame pointer, a multiple of 16.
    pub(crate) const fn size(&self) -> u32 {
        self.size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arguments::{Registers, StackSlots};
    use crate::fixture;

    const WORDS: Convention<()> = Convention {
        integers: &[(); 8],
        float_count: 8,
        registers: Registers::ByKind,
        stack: StackSlots::Words,
        shadow_size: 0,
    };

    #[test]
    fn a_frame_is_a_multiple_of_16_bytes_up_to_its_bound() {
        assert_eq!(Frame::bounded(0), Ok(0));
        assert_eq!(Frame::bounded(1), Ok(16));
        assert_eq!(Frame::bounded(16), Ok(16));
        assert_eq!(Frame::bounded(17), Ok(32));
        // 2^24 - 32, so 16 bytes above a frame are still below 2^24.
        assert_eq!(Frame::SIZE_MAX, 16_777_184);
        assert_eq!(Frame::bounded(16_777_169), Ok(16_777_184));
        assert_eq!(Frame::bounded(16_777_184), Ok(16_777_184));
        assert_eq!(Frame::bounded(16_777_185), Err(FrameTooLarge));
        // A sum of sizes that saturated.
        assert_eq!(Frame::bounded(u64::MAX), Err(FrameTooLarge));
    }

    #[test]
    fn every_local_has_its_slot_above_what_calls_pass() {
        let (program, _) = fixture::program(
            "struct Pair { x: i64, y: i64 }
struct Odd { a: u8, b: u8, c: u8 }
fn nine(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64, i: i64, j: u8) { }
fn two(odd: Odd, pair: Pair, last: Odd) { }
fn frame(flag: bool, pair: Pair, n: i32) -> Pair {
    nine(1, 2, 3, 4, 5, 6, 7, 8, 9, 10)
    two(Odd(a: 1, b: 2, c: 3), pair.move(), Odd(a: 4, b: 5, c: 6))
    Pair(x: 3, y: 4)
}
fn leaf(a: u8, b: i16) -> i64 { 5 }
fn main() {
    frame(true, Pair(x: 1, y: 2), 3).drop()
    leaf(1, 2).drop()
}",
        );
        let mir = |name: &str| {
            let mut bodies = program.bodies();
            bodies
                .find(|&(instance, _)| program.name(program.instance(instance).def) == name)
                .unwrap()
                .1
        };
        let mut frame = Frame::default();
        let mut arguments = Arguments::default();

        // `nine` passes two arguments on the stack, 16 bytes, and `two` three copies: 3
        // bytes, 16 at the next multiple of 8, and 3 more, so 27 from 16 to 43.
        let body = mir("frame");
        assert_eq!(
            frame.lay_out(&program, body, &mut arguments, WORDS, None),
            Ok(())
        );
        assert_eq!(frame.copies(), 16);
        // The result at the next multiple of 8, then a byte, the address of the struct that
        // is a parameter, and the `i32`.
        assert_eq!(frame.home(Mir::RESULT), Home::Direct(48));
        assert_eq!(frame.home(Mir::param(0)), Home::Direct(64));
        assert_eq!(frame.home(Mir::param(1)), Home::Indirect(72));
        assert_eq!(frame.home(Mir::param(2)), Home::Direct(80));
        // The temporaries follow: nothing for a call that returns nothing, an `Odd` of 3
        // bytes, the `Pair` the call copies at the next multiple of 8, and the other `Odd`.
        // Then where the result goes, at the next multiple of 8, in a frame of 120 bytes
        // rounded up.
        let local = |nth| body.locals.ids().nth(nth).unwrap();
        assert_eq!(body.locals.len(), 9);
        assert_eq!(frame.home(local(4)), Home::Direct(84));
        assert_eq!(frame.home(local(5)), Home::Direct(84));
        assert_eq!(frame.home(local(6)), Home::Direct(88));
        assert_eq!(frame.home(local(7)), Home::Direct(104));
        assert_eq!(frame.home(local(8)), Home::Direct(107));
        assert_eq!(frame.result(), Some(112));
        assert_eq!(frame.size(), 128);

        // Locals of more bytes than are counted are a frame past its bound, not a small one.
        let (huge, entry) = fixture::huge();
        let lay_out = frame.lay_out(&huge, huge.mir(entry), &mut arguments, WORDS, None);
        assert_eq!(lay_out, Err(FrameTooLarge));

        // With no call and a result in a register: three slots, 8 bytes, a byte, and two
        // at the next multiple of 2.
        assert_eq!(
            frame.lay_out(&program, mir("leaf"), &mut arguments, WORDS, None),
            Ok(())
        );
        assert_eq!(frame.copies(), 0);
        assert_eq!(frame.home(Mir::RESULT), Home::Direct(0));
        assert_eq!(frame.home(Mir::param(0)), Home::Direct(8));
        assert_eq!(frame.home(Mir::param(1)), Home::Direct(10));
        assert_eq!(frame.result(), None);
        assert_eq!(frame.size(), 16);

        // A call of the system's library leaves what its own rule does: 32 bytes, then a word
        // for the result, which is nothing here, and one local of 8.
        let source = "unsafe extern fn Beep(a: i64) -> i64
fn main() { unsafe { Beep(1) }.drop() }";
        let (program, entry) = fixture::program_for(source, fixture::MACOS);
        let shadowed = Convention {
            shadow_size: 32,
            ..WORDS
        };
        let body = program.mir(entry);
        for (external, copies, size) in [(None, 0, 16), (Some(shadowed), 32, 48)] {
            let laid_out = frame.lay_out(&program, body, &mut arguments, WORDS, external);
            assert_eq!(laid_out, Ok(()));
            assert_eq!((frame.copies(), frame.size()), (copies, size));
        }
    }
}
