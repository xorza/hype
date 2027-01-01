#include "primitives.h"
#include "base/arena.h"
#include "builder.h"
#include "calls.h"
#include "constants.h"
#include "manifest/manifest.h"
#include "mir.h"
#include "operands.h"
#include "scopes.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/text.h"
#include "syntax/node.h"
#include "target/platform.h"
#include <assert.h>
#include <string.h>

static Operand literal_text(Lowering *l, const Expr *call, Type type, Text text) {
    Expr *e = new_expr(l->b.storage, call->node, LITERAL, type, NULL);
    e->value.text = text;
    return operand(l, e);
}
Operand panic_place(Lowering *l, const Expr *call) {
    const Type type = reference_to(l->b.checked->program->arena, SHARED_REF, primitive("Str"));
    if (l->function->panics_at_caller) {
        return (Operand){.type = type, .slot = l->function->arity};
    }
    Buffer text = {.arena = l->b.storage};
    write_location(&text, l->function, call->node->first->span);
    write_string(&text, ": panic: ");
    return literal_text(l, call, type, (Text){.data = text.data, .length = text.length});
}
static Operand lent_copy(Lowering *l, const Expr *call, Expr *source, Operand side) {
    const size_t copy = local(l, side.type, NULL);
    emit(&l->b, (Instruction){.kind = COPY, .args = (Operand[1]){side}, .dest = copy, .at = call});
    const Type ref = reference_to(l->b.checked->program->arena, SHARED_REF, side.type);
    const size_t slot = local(l, ref, NULL);
    emit(&l->b, (Instruction){.kind = ADDRESS,
                              .args = (Operand[1]){{.type = side.type, .slot = copy}},
                              .dest = slot,
                              .at = call,
                              .type = ref,
                              .data.address.of = source});
    return (Operand){.type = ref, .slot = slot};
}
static Operand shown_side(Lowering *l, const Expr *call, Expr *source, Operand side, Type target) {
    const bool lent = call->first->kind == CALL;
    const Type compared = lent ? *element_of(side.type) : side.type;
    const bool need_ref = !lent || unsized(compared);
    const Type shown = need_ref ? side.type : compared;
    if (need_ref) {
        side = lent_copy(l, call, source, side);
    }
    Trait *show = object_bound(*element_of(target))->trait;
    Bound goal = {.trait = show, .args = fresh_arguments(l->b.storage, show->generics)};
    goal.args.args[0].type = shown;
    if (select_impl(l->b.checked->program->arena, &goal).kind == MISSING) {
        const char *name = COMBINE(l->b.storage, "`", compared.name, "`, which has no `Show`");
        const Type str = reference_to(l->b.checked->program->arena, SHARED_REF, primitive("Str"));
        side = lent_copy(l, call, source,
                         literal_text(l, call, str, (Text){.data = name, .length = strlen(name)}));
    }
    const size_t slot = local(l, target, NULL);
    emit(&l->b, (Instruction){.kind = ERASE_TYPE,
                              .args = (Operand[1]){side},
                              .dest = slot,
                              .at = call,
                              .type = target});
    return (Operand){.type = target, .slot = slot};
}
bool lower_comparison_assertion(Lowering *l, const Expr *call) {
    const Expr *cond = call->first;
    if ((cond->kind != BINARY && cond->kind != CALL) || cond->node->kind != N_BINARY) {
        return false;
    }
    const Tag op = tag_of(cond->node, R_OP);
    Function *fail = lang_function(l->b.checked, LI_ASSERT_FAILED_AT);
    if (!fail || op < V_EQ || op > V_GE) {
        return false;
    }
    if (fail->invalid || fail->arity != 4 || !reference(fail->params[2].type) ||
        element_of(fail->params[2].type)->kind != DYN_TYPE) {
        return false;
    }
    Expr *left = cond->first, *right = left->next;
    const size_t holds = local(l, cond->type, NULL);
    Operand *sides = NULL;
    if (left->kind == TAKE || right->kind == TAKE) {
        sides = NEW(l->b.storage, Operand, 2);
        sides[0] = in_temp(l, left);
        sides[1] = in_temp(l, right);
    } else {
        sides = call_arguments(l, left, 2, NO_INTRINSIC);
    }
    if (cond->kind == BINARY) {
        emit(&l->b, (Instruction){.kind = CALCULATE,
                                  .data.op = op,
                                  .at = cond,
                                  .dest = holds,
                                  .args = (Operand[2]){sides[0], sides[1]}});
    } else {
        BasicBlock *next = fresh(&l->b);
        emit(&l->b, (Instruction){.kind = INVOKE,
                                  .at = cond,
                                  .dest = holds,
                                  .args = sides,
                                  .target = next,
                                  .arg_count = 2,
                                  .data.call.callee = cond->value.callee});
        place(&l->b, next);
    }
    BasicBlock *failure = fresh(&l->b), *next = fresh(&l->b);
    branch(&l->b, (Operand){.slot = holds, .type = cond->type}, 0, failure, next);
    place(&l->b, failure);
    Cleanup *mark = l->cleanup;
    static const char *const operators[] = {"==", "!=", "<", "<=", ">", ">="};
    const char *name = operators[op - V_EQ];
    Operand *args = NEW(l->b.storage, Operand, 4);
    args[0] = panic_place(l, call);
    args[1] =
        literal_text(l, call, fail->params[1].type, (Text){.data = name, .length = strlen(name)});
    args[2] = shown_side(l, call, left, sides[0], fail->params[2].type);
    args[3] = shown_side(l, call, right, sides[1], fail->params[3].type);
    const size_t result = local(l, fail->result, NULL);
    BasicBlock *after = fresh(&l->b);
    emit(&l->b, (Instruction){.kind = INVOKE,
                              .at = call,
                              .dest = result,
                              .args = args,
                              .target = after,
                              .arg_count = 4,
                              .data.call.callee = fail});
    place(&l->b, after);
    unwind(l, mark, call);
    jump(&l->b, next);
    place(&l->b, next);
    return true;
}
void emit_check(Lowering *l, const Expr *at, Operand value, Trap trap, BasicBlock *next) {
    Operand args[2] = {value};
    size_t count = 1;
    if (l->function->panics_at_caller && of_caller(trap)) {
        const Type text = reference_to(l->b.checked->program->arena, SHARED_REF, primitive("Str"));
        const char *what = trap_message(trap);
        args[count++] = literal_text(l, at, text, (Text){.data = what, .length = strlen(what)});
    }
    emit(&l->b, (Instruction){.kind = ASSERT_VALUE,
                              .at = at,
                              .args = args,
                              .arg_count = count,
                              .target = next,
                              .data.trap = trap});
}
static void assert_true(Lowering *l, const Expr *at, Operand value, Trap trap) {
    BasicBlock *after = fresh(&l->b);
    emit_check(l, at, value, trap, after);
    place(&l->b, after);
    if (at->type.kind == NEVER) {
        stop_after_never(l);
    }
}
typedef struct {
    const Expr *call;
    Type text;
    Expr **tail;
    size_t count;
} FileTexts;
static void add_file(Lowering *l, FileTexts *to, const char *path, Text source) {
    const Text parts[2] = {{.data = path, .length = strlen(path)}, source};
    for (size_t i = 0; i < 2; i++) {
        Expr *part = new_expr(l->b.storage, to->call->node, LITERAL, to->text, NULL);
        part->value.text = parts[i];
        *to->tail = part;
        to->tail = &part->next;
        ++to->count;
    }
}
// The files of the library, the path of each, from the library's folder, before its text.
static Operand library_files(Lowering *l, const Expr *call) {
    Expr *files = NULL;
    FileTexts texts = {.call = call, .text = *element_of(*element_of(call->type)), .tail = &files};
    for (Library which = LIBRARY_CORE; which < LIBRARY_COUNT; ++which) {
        const Package *p = l->b.checked->program->library[which];
        if (!p) {
            continue;
        }
        const char *folder = COMBINE(l->b.storage, library_label(which), "/");
        add_file(l, &texts, COMBINE(l->b.storage, folder, "package.hon"),
                 p->manifest.syntax.file.text);
        const char *source = COMBINE(l->b.storage, folder, "src/");
        for (const Module *m = p->modules; m; m = m->next) {
            // The options have the file of the manifest.
            if (m->syntax == &p->manifest.syntax) {
                continue;
            }
            add_file(l, &texts, COMBINE(l->b.storage, source, m->name, ".hype"),
                     m->syntax->file.text);
        }
    }
    const Argument length = {.type = primitive("usize"), .bits = texts.count};
    Expr *array = new_expr(l->b.storage, call->node, ARRAY,
                           array_of(l->b.storage, texts.text, length), files);
    Expr *lent =
        new_expr(l->b.storage, call->node, BORROW,
                 reference_to(l->b.checked->program->arena, SHARED_REF, array->type), array);
    Expr *slice = new_expr(l->b.storage, call->node, UNSIZE, call->type, lent);
    const Type ref = reference_to(l->b.checked->program->arena, SHARED_REF, call->type);
    const size_t slot = local(l, ref, NULL);
    emit(&l->b,
         (Instruction){.kind = ADDRESS,
                       .at = call,
                       .type = ref,
                       .dest = slot,
                       .args = (Operand[1]){{.type = call->type, .slot = SIZE_MAX}},
                       .data.address = {.of = slice, .start = promote(l->b.checked, slice)}});
    return pointed_to(l->b.storage, (Operand){.type = ref, .slot = slot});
}
// The reference to the file that `call` embeds, as a text: the package of the body holds it, as the
// check says.
static Operand embedded(Lowering *l, const Expr *call) {
    Asset *asset = asset_at(l->function->package, *call->value.callee->generics.args[0].text);
    assert(asset);
    Arena *arena = l->b.checked->program->arena;
    const Type text = reference_to(arena, SHARED_REF, primitive("Str"));
    if (asset->stored == SIZE_MAX) {
        Expr *literal = new_expr(arena, call->node, LITERAL, text, NULL);
        literal->value.text = asset->bytes;
        asset->stored = promote(l->b.checked, literal);
    }
    return (Operand){.type = text,
                     .slot = SIZE_MAX,
                     .value = asset->stored,
                     .kind = TEXT_OPERAND,
                     .source.text = &asset->bytes};
}
// `value`, an integer, with the lowest bits that `type` holds.
static Instruction wrapped(const Expr *at, Type type, Operand *value) {
    return (Instruction){
        .kind = INTRINSIC, .at = at, .type = type, .args = value, .data.builtin = {.op = WRAPPING}};
}
// A count of the bits of `value`, as a `u32`: of its bits as a number with no sign, in whose type
// each count is, as a type of `n` bits holds `n`.
static Instruction bit_count(Lowering *l, const Expr *at, Builtin op, Operand *value) {
    Type type = value->type;
    if (type.kind == SIGNED) {
        type = primitive(COMBINE(l->b.storage, "u", type.name + 1));
        Instruction bits = wrapped(at, type, NEW(l->b.storage, Operand, 1));
        bits.args[0] = *value;
        *value = (Operand){.type = type, .slot = local(l, type, NULL)};
        bits.dest = value->slot;
        emit(&l->b, bits);
    }
    Instruction count = {
        .kind = INTRINSIC, .at = at, .type = type, .args = value, .data.builtin = {.op = op}};
    if (type.bits == 32) {
        return count;
    }
    Operand *counted = NEW(l->b.storage, Operand, 1);
    *counted = (Operand){.type = type, .slot = local(l, type, NULL)};
    count.dest = counted->slot;
    emit(&l->b, count);
    return wrapped(at, at->type, counted);
}
bool lower_primitive(Lowering *l, const Expr *expr, size_t dest, Operand *args) {
    const Function *f = expr->value.callee;
    const Intrinsic op = f->intrinsic;
    Operand computed_value = {.slot = SIZE_MAX};
    Instruction i = {.at = expr, .dest = dest, .args = args};
    static const Builtin operators[INTRINSIC_COUNT] = {[ADD_WRAPPING] = WRAP_ADD,
                                                       [SUB_WRAPPING] = WRAP_SUB,
                                                       [MUL_WRAPPING] = WRAP_MUL,
                                                       [ONES_OF] = COUNT_ONES,
                                                       [ZEROS_BEFORE] = LEADING_ZEROS,
                                                       [ZEROS_AFTER] = TRAILING_ZEROS,
                                                       [ROOT_OF] = SQUARE_ROOT,
                                                       [FLOOR_OF] = FLOOR,
                                                       [CEIL_OF] = CEIL,
                                                       [TRUNC_OF] = TRUNC,
                                                       [FUSED_MUL_ADD] = MUL_ADD};
    switch (op) {
    case ONES_OF:
    case ZEROS_BEFORE:
    case ZEROS_AFTER:
        i = bit_count(l, expr, operators[op], args);
        i.dest = dest;
        break;
    case ADD_WRAPPING:
    case SUB_WRAPPING:
    case MUL_WRAPPING:
    case ROOT_OF:
    case FLOOR_OF:
    case CEIL_OF:
    case TRUNC_OF:
    case FUSED_MUL_ADD:
        i.kind = INTRINSIC;
        i.type = expr->type;
        i.data.builtin.op = operators[op];
        break;
    case LIBRARY_FILES:
        i.kind = COPY;
        computed_value = library_files(l, expr);
        i.args = &computed_value;
        break;
    case EMBED_TEXT:
    case EMBED_BYTES:
        i.kind = op == EMBED_TEXT ? COPY : CAST;
        i.type = expr->type;
        i.data.cast = CAST_SAME_BYTES;
        computed_value = embedded(l, expr);
        i.args = &computed_value;
        break;
    case TARGET_OS:
    case TARGET_ARCH: {
        const Target target = l->b.checked->program->target;
        const char *name = op == TARGET_OS ? os_variant(target.os) : arch_variant(target.arch);
        const Variant *variant = variant_named(record_if_any(expr->type), name);
        assert(variant && !variant->count);
        i.kind = ASSEMBLE;
        i.type = expr->type;
        i.data.variant = variant;
        i.args = NULL;
        break;
    }
    case ARRAY_FILLED:
        i.kind = REPEAT_VALUE;
        i.type = expr->type;
        break;
    case SIZE_OF:
    case ALIGN_OF:
        i.kind = QUERY_LAYOUT;
        i.args = NULL;
        i.data.measured.word = op == SIZE_OF ? TABLE_SIZE : TABLE_ALIGNMENT;
        i.data.measured.of = &f->generics.args[0].type;
        break;
    case PTR_ADD:
    case PTR_SUB:
    case PTR_DISTANCE:
        i.kind = OFFSET;
        i.type = expr->type;
        i.data.step = op;
        break;
    case FROM_PARTS:
    case FROM_PARTS_MUT:
        i.kind = MAKE_SLICE;
        i.type = expr->type;
        break;
    case PTR_CAST:
    case PTR_CAST_MUT:
    case PTR_ADDRESS:
    case FROM_ADDRESS:
        i.kind = CAST;
        i.type = expr->type;
        i.data.cast = op == PTR_ADDRESS    ? CAST_TO_ADDRESS
                      : op == FROM_ADDRESS ? CAST_FROM_ADDRESS
                                           : CAST_SAME_BYTES;
        if (layout_of(expr->type).size < layout_of(args[0].type).size) {
            args[0].type = primitive("usize");
        }
        break;
    case SLICE_PTR:
    case SLICE_MUT_PTR:
    case STR_BYTES:
    case STR_FROM_BYTES:
        i.kind = CAST;
        i.type = expr->type;
        args[0].moving = false;
        if (layout_of(expr->type).size < layout_of(args[0].type).size) {
            args[0].type = primitive("usize");
        }
        break;
    case VALUE_SIZE:
    case VALUE_ALIGN:
        i.data.measured.word = op == VALUE_SIZE ? TABLE_SIZE : TABLE_ALIGNMENT;
        measure_pointee(&i);
        break;
    case SEQ_LEN:
        i.kind = LENGTH;
        args[0] = pointed_to(l->b.storage, args[0]);
        break;
    case PTR_READ:
        i.kind = COPY;
        args[0] = pointed_to(l->b.storage, args[0]);
        break;
    case PTR_DROP:
        destroy(l, pointed_to(l->b.storage, args[0]), expr);
        return true;
    case PTR_WRITE: {
        const Operand target = pointed_to(l->b.storage, args[0]);
        args[0] = args[1];
        i.kind = COPY;
        i.dest = target.slot;
        i.field = target.field;
        break;
    }
    case PANIC_END:
    case OUT_OF_MEMORY:
    case UNREACHABLE_CODE:
    case NOT_IMPLEMENTED: {
        const Trap trap = op == PANIC_END          ? FINISH_PANIC
                          : op == OUT_OF_MEMORY    ? ALLOC_FAILED
                          : op == UNREACHABLE_CODE ? REACHED_UNREACHABLE
                                                   : UNIMPLEMENTED;
        assert_true(l, expr, number_operand(primitive("bool"), 0), trap);
        return true;
    }
    case FORGET: {
        const size_t slot = temporary(&l->b, args[0].type).slot;
        emit(&l->b, (Instruction){.kind = LIVE, .dest = slot});
        emit(&l->b,
             (Instruction){.kind = COPY, .args = (Operand[1]){args[0]}, .dest = slot, .at = expr});
        emit(&l->b, (Instruction){.kind = DEAD, .dest = slot, .at = expr});
        return true;
    }
    case PANIC: {
        Function *panic = lang_function(l->b.checked, LI_PANIC_AT);
        if (!panic || panic->invalid || panic->arity != 2) {
            return false;
        }
        Operand *params = NEW(l->b.storage, Operand, 2);
        params[0] = panic_place(l, expr);
        params[1] = args[0];
        BasicBlock *next = fresh(&l->b);
        emit_value(l, (Instruction){.kind = INVOKE,
                                    .dest = dest,
                                    .at = expr,
                                    .args = params,
                                    .target = next,
                                    .arg_count = 2,
                                    .data.call.callee = panic});
        place(&l->b, next);
        stop_after_never(l);
        return true;
    }
    case ASSERT_TRUE:
        assert_true(l, expr, args[0], ASSERT_FAILED);
        return true;
    default:
        return false;
    }
    emit_value(l, i);
    return true;
}
