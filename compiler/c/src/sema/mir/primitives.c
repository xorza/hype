#include "primitives.h"
#include "base/arena.h"
#include "constants.h"
#include "lower.h"
#include "manifest/manifest.h"
#include "mir.h"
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
#include "source/text.h"
#include "syntax/node.h"
#include "target/platform.h"
#include <assert.h>
#include <string.h>

static Operand literal_text(Builder *b, const Expr *call, Type type, Text text) {
    Expr *e = new_expr(b->storage, call->node, LITERAL, type, NULL);
    e->value.text = text;
    return operand(b, e);
}
static Operand panic_place(Builder *b, const Expr *call, Type type) {
    Buffer text = {.arena = b->storage};
    write_location(&text, b->function, call);
    write_string(&text, ": panic: ");
    return literal_text(b, call, type, (Text){.data = text.data, .length = text.length});
}
static Operand lent_copy(Builder *b, const Expr *call, Expr *source, Operand side) {
    const size_t copy = local(b, side.type, NULL);
    emit(b, (Instruction){.kind = COPY, .args = (Operand[1]){side}, .dest = copy, .at = call});
    const Type ref = reference_to(b->checked->program->arena, SHARED_REF, side.type);
    const size_t slot = local(b, ref, NULL);
    emit(b, (Instruction){.kind = ADDRESS,
                          .args = (Operand[1]){{.type = side.type, .slot = copy}},
                          .dest = slot,
                          .at = call,
                          .type = ref,
                          .data.address.of = source});
    return (Operand){.type = ref, .slot = slot};
}
static Operand shown_side(Builder *b, const Expr *call, Expr *source, Operand side, Type target) {
    const bool lent = call->first->kind == CALL;
    const Type compared = lent ? *element_of(side.type) : side.type;
    const bool need_ref = !lent || unsized(compared);
    const Type shown = need_ref ? side.type : compared;
    if (need_ref) {
        side = lent_copy(b, call, source, side);
    }
    Trait *show = object_bound(*element_of(target))->trait;
    Bound goal = {.trait = show, .args = fresh_arguments(b->storage, show->generics)};
    goal.args.args[0].type = shown;
    if (select_impl(b->checked->program->arena, &goal).kind == MISSING) {
        const char *name = combine(b->storage, "`", compared.name, "`, which has no `Show`");
        const Type str = reference_to(b->checked->program->arena, SHARED_REF, primitive("Str"));
        side = lent_copy(b, call, source,
                         literal_text(b, call, str, (Text){.data = name, .length = strlen(name)}));
    }
    const size_t slot = local(b, target, NULL);
    emit(b, (Instruction){.kind = ERASE_TYPE,
                          .args = (Operand[1]){side},
                          .dest = slot,
                          .at = call,
                          .type = target});
    return (Operand){.type = target, .slot = slot};
}
bool lower_comparison_assertion(Builder *b, const Expr *call) {
    const Expr *cond = call->first;
    if ((cond->kind != BINARY && cond->kind != CALL) || cond->node->kind != N_BINARY) {
        return false;
    }
    const Tag op = tag_of(cond->node, R_OP);
    Function *fail = lang_function(b->checked, LI_ASSERT_FAILED_AT);
    if (!fail || op < V_EQ || op > V_GE) {
        return false;
    }
    if (fail->invalid || fail->arity != 4 || !reference(fail->params[2].type) ||
        element_of(fail->params[2].type)->kind != DYN_TYPE) {
        return false;
    }
    Expr *left = cond->first, *right = left->next;
    const size_t holds = local(b, cond->type, NULL);
    Operand *sides = NULL;
    if (left->kind == TAKE || right->kind == TAKE) {
        sides = NEW(b->storage, Operand, 2);
        sides[0] = in_temp(b, left);
        sides[1] = in_temp(b, right);
    } else {
        sides = call_arguments(b, left, 2, NO_INTRINSIC);
    }
    if (cond->kind == BINARY) {
        emit(b, (Instruction){.kind = CALCULATE,
                              .data.op = op,
                              .at = cond,
                              .dest = holds,
                              .args = (Operand[2]){sides[0], sides[1]}});
    } else {
        BasicBlock *next = fresh(b);
        emit(b, (Instruction){.kind = INVOKE,
                              .at = cond,
                              .dest = holds,
                              .args = sides,
                              .target = next,
                              .arg_count = 2,
                              .data.call.callee = cond->value.callee});
        place(b, next);
    }
    BasicBlock *failure = fresh(b), *next = fresh(b);
    branch(b, (Operand){.slot = holds, .type = cond->type}, 0, failure, next);
    place(b, failure);
    Cleanup *mark = b->cleanup;
    static const char *const operators[] = {"==", "!=", "<", "<=", ">", ">="};
    const char *name = operators[op - V_EQ];
    Operand *args = NEW(b->storage, Operand, 4);
    args[0] = panic_place(b, call, fail->params[0].type);
    args[1] =
        literal_text(b, call, fail->params[1].type, (Text){.data = name, .length = strlen(name)});
    args[2] = shown_side(b, call, left, sides[0], fail->params[2].type);
    args[3] = shown_side(b, call, right, sides[1], fail->params[3].type);
    const size_t result = local(b, fail->result, NULL);
    BasicBlock *after = fresh(b);
    emit(b, (Instruction){.kind = INVOKE,
                          .at = call,
                          .dest = result,
                          .args = args,
                          .target = after,
                          .arg_count = 4,
                          .data.call.callee = fail});
    place(b, after);
    unwind(b, mark, call);
    jump(b, next);
    place(b, next);
    return true;
}
static void assert_true(Builder *b, const Expr *at, Operand value, Trap trap) {
    BasicBlock *after = fresh(b);
    emit(b, (Instruction){.kind = ASSERT_VALUE,
                          .at = at,
                          .args = (Operand[1]){value},
                          .target = after,
                          .data.trap = trap});
    place(b, after);
    if (at->type.kind == NEVER) {
        stop_after_never(b);
    }
}
typedef struct {
    const Expr *call;
    Type text;
    Expr **tail;
    size_t count;
} FileTexts;
static void add_file(Builder *b, FileTexts *to, const char *path, Text source) {
    const Text parts[2] = {{.data = path, .length = strlen(path)}, source};
    for (size_t i = 0; i < 2; i++) {
        Expr *part = new_expr(b->storage, to->call->node, LITERAL, to->text, NULL);
        part->value.text = parts[i];
        *to->tail = part;
        to->tail = &part->next;
        ++to->count;
    }
}
// The files of the library, the path of each, from the library's folder, before its text.
static Operand library_files(Builder *b, const Expr *call) {
    Expr *files = NULL;
    FileTexts texts = {.call = call, .text = *element_of(*element_of(call->type)), .tail = &files};
    for (Library which = LIBRARY_CORE; which < LIBRARY_COUNT; ++which) {
        const Package *p = b->checked->program->library[which];
        if (!p) {
            continue;
        }
        const char *folder = combine(b->storage, library_label(which), "/", "");
        add_file(b, &texts, combine(b->storage, folder, "package.hon", ""),
                 p->manifest.syntax.file.text);
        const char *source = combine(b->storage, folder, "src/", "");
        for (const Module *m = p->modules; m; m = m->next) {
            // The options have the file of the manifest.
            if (m->syntax == &p->manifest.syntax) {
                continue;
            }
            add_file(b, &texts, combine(b->storage, source, m->name, ".hype"),
                     m->syntax->file.text);
        }
    }
    const Argument length = {.type = primitive("usize"), .bits = texts.count};
    Expr *array =
        new_expr(b->storage, call->node, ARRAY, array_of(b->storage, texts.text, length), files);
    Expr *lent = new_expr(b->storage, call->node, BORROW,
                          reference_to(b->checked->program->arena, SHARED_REF, array->type), array);
    Expr *slice = new_expr(b->storage, call->node, UNSIZE, call->type, lent);
    const Type ref = reference_to(b->checked->program->arena, SHARED_REF, call->type);
    const size_t slot = local(b, ref, NULL);
    emit(b, (Instruction){.kind = ADDRESS,
                          .at = call,
                          .type = ref,
                          .dest = slot,
                          .args = (Operand[1]){{.type = call->type, .slot = SIZE_MAX}},
                          .data.address = {.of = slice, .start = promote(b->checked, slice)}});
    return pointed_to(b->storage, (Operand){.type = ref, .slot = slot});
}
bool lower_primitive(Builder *b, const Expr *expr, size_t dest, Operand *args) {
    const Function *f = expr->value.callee;
    const Intrinsic op = f->intrinsic;
    Operand computed_value = {.slot = SIZE_MAX};
    Instruction i = {.at = expr, .dest = dest, .args = args};
    switch (op) {
    case LIBRARY_FILES:
        i.kind = COPY;
        computed_value = library_files(b, expr);
        i.args = &computed_value;
        break;
    case TARGET_OS:
    case TARGET_ARCH: {
        const Target target = b->checked->program->target;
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
        args[0] = pointed_to(b->storage, args[0]);
        break;
    case PTR_READ:
        i.kind = COPY;
        args[0] = pointed_to(b->storage, args[0]);
        break;
    case PTR_DROP:
        destroy(b, pointed_to(b->storage, args[0]), expr);
        return true;
    case PTR_WRITE: {
        const Operand target = pointed_to(b->storage, args[0]);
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
        assert_true(b, expr, (Operand){.type = primitive("bool"), .slot = SIZE_MAX}, trap);
        return true;
    }
    case FORGET: {
        const size_t slot = add_local(b->storage, b->mir, args[0].type, NULL);
        emit(b, (Instruction){.kind = LIVE, .dest = slot});
        emit(b,
             (Instruction){.kind = COPY, .args = (Operand[1]){args[0]}, .dest = slot, .at = expr});
        emit(b, (Instruction){.kind = DEAD, .dest = slot, .at = expr});
        return true;
    }
    case PANIC: {
        Function *panic = lang_function(b->checked, LI_PANIC_AT);
        if (!panic || panic->invalid || panic->arity != 2) {
            return false;
        }
        Operand *params = NEW(b->storage, Operand, 2);
        params[0] = panic_place(b, expr, panic->params[0].type);
        params[1] = args[0];
        BasicBlock *next = fresh(b);
        emit(b, (Instruction){.kind = INVOKE,
                              .dest = dest,
                              .at = expr,
                              .args = params,
                              .target = next,
                              .arg_count = 2,
                              .data.call.callee = panic});
        place(b, next);
        stop_after_never(b);
        return true;
    }
    case ASSERT_TRUE:
        assert_true(b, expr, args[0], ASSERT_FAILED);
        return true;
    default:
        return false;
    }
    emit(b, i);
    return true;
}
